mod ai_scout;
mod ingest;
mod live;
mod models;
mod scouting;

use ai_scout::{AssistantQueryResponse, PlayerAiDossierResponse};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use live::LiveMatchReport;
use models::{HealthResponse, MatchSummaryResponse};
use scouting::{ScoutFilter, ScoutedPlayerMetrics, SimilarPlayerMatch};
use serde::{Deserialize, Serialize};
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};
use std::net::SocketAddr;
use tower_http::cors::CorsLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone)]
pub struct AppState {
    pub db: Option<PgPool>,
}

#[derive(Debug, Deserialize)]
pub struct IngestQuery {
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct ScoutingQuery {
    pub min_passes: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct AssistantPromptRequest {
    pub prompt: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct PitchShotEvent {
    pub player_name: Option<String>,
    pub team_name: String,
    pub minute: i32,
    pub location_x: f64,
    pub location_y: f64,
    pub end_x: Option<f64>,
    pub end_y: Option<f64>,
    pub xg: Option<f64>,
    pub outcome: Option<String>,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health_check))
        .route(
            "/api/v1/matches/:match_id/players/summary",
            get(get_match_player_summary),
        )
        .route(
            "/api/v1/matches/:match_id/ingest",
            post(ingest_match_events),
        )
        .route(
            "/api/v1/matches/:match_id/shots",
            get(get_match_shots_from_db),
        )
        .route(
            "/api/v1/ingest/competition/:comp_id/season/:season_id",
            post(ingest_competition_season),
        )
        .route("/api/v1/scouting/players", get(list_scouted_players))
        .route(
            "/api/v1/scouting/players/:player_id/similar",
            get(find_similar_players),
        )
        .route(
            "/api/v1/scouting/players/:player_id/dossier",
            get(get_player_ai_dossier),
        )
        .route(
            "/api/v1/scouting/assistant/query",
            post(query_ai_scouting_assistant),
        )
        .route(
            "/api/v1/live/:league/matches/:event_id",
            get(get_live_match_report),
        )
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn health_check(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        engine: "openscout-core-rust",
        db_connected: state.db.is_some(),
    })
}

async fn get_live_match_report(
    State(state): State<AppState>,
    Path((league, event_id)): Path<(String, String)>,
) -> Result<Json<LiveMatchReport>, (StatusCode, String)> {
    let report = live::fetch_live_match_report(&league, &event_id)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("Live feed fetch failed: {e}")))?;

    if let Some(pool) = &state.db {
        if let Err(err) = live::save_live_match_to_db(pool, &report).await {
            tracing::warn!("Failed to persist live match snapshot: {err}");
        }
    }

    Ok(Json(report))
}

async fn get_match_player_summary(
    Path(match_id): Path<i32>,
) -> Result<Json<MatchSummaryResponse>, (StatusCode, String)> {
    let events = ingest::fetch_statsbomb_events(match_id)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("StatsBomb fetch failed: {e}")))?;

    let players = ingest::summarize_players(&events);
    Ok(Json(MatchSummaryResponse {
        match_id,
        total_events: events.len(),
        players,
    }))
}

async fn ingest_match_events(
    State(state): State<AppState>,
    Path(match_id): Path<i32>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected. Start Docker and set DATABASE_URL.".to_string(),
        ));
    };

    let events = ingest::fetch_statsbomb_events(match_id)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("StatsBomb fetch failed: {e}")))?;

    let inserted = ingest::persist_events_to_db(pool, match_id, &events, None)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB insert failed: {e}")))?;

    Ok(Json(serde_json::json!({
        "match_id": match_id,
        "fetched_events": events.len(),
        "inserted_rows": inserted
    })))
}

async fn ingest_competition_season(
    State(state): State<AppState>,
    Path((comp_id, season_id)): Path<(i32, i32)>,
    Query(query): Query<IngestQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected. Start Docker and set DATABASE_URL.".to_string(),
        ));
    };

    let limit = query.limit.unwrap_or(5).min(20);
    let matches = ingest::fetch_competition_matches(comp_id, season_id)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("StatsBomb matches fetch failed: {e}")))?;

    let mut total_events = 0usize;
    let mut total_inserted = 0usize;
    let mut ingested_match_ids = Vec::new();

    for meta in matches.iter().take(limit) {
        let t0 = std::time::Instant::now();
        tracing::info!("Fetching StatsBomb events for match {}...", meta.match_id);
        let events = ingest::fetch_statsbomb_events(meta.match_id)
            .await
            .map_err(|e| (StatusCode::BAD_GATEWAY, format!("Events fetch failed: {e}")))?;
        let fetch_ms = t0.elapsed().as_millis();

        let t1 = std::time::Instant::now();
        let inserted = ingest::persist_events_to_db(pool, meta.match_id, &events, Some(meta))
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB insert failed: {e}")))?;
        let db_ms = t1.elapsed().as_millis();

        tracing::info!(
            "Match {}: fetched {} events in {}ms, inserted {} rows in {}ms",
            meta.match_id,
            events.len(),
            fetch_ms,
            inserted,
            db_ms
        );
        total_events += events.len();
        total_inserted += inserted;
        ingested_match_ids.push(meta.match_id);
    }

    Ok(Json(serde_json::json!({
        "competition_id": comp_id,
        "season_id": season_id,
        "matches_processed": ingested_match_ids.len(),
        "match_ids": ingested_match_ids,
        "total_events": total_events,
        "inserted_rows": total_inserted
    })))
}

async fn list_scouted_players(
    State(state): State<AppState>,
    Query(query): Query<ScoutingQuery>,
) -> Result<Json<Vec<ScoutedPlayerMetrics>>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected.".to_string(),
        ));
    };

    let filter = ScoutFilter {
        min_passes: query.min_passes.unwrap_or(10),
        limit: query.limit.unwrap_or(25).min(100),
        ..Default::default()
    };
    let rows = scouting::query_scouted_players(pool, &filter)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Scouting query failed: {e}")))?;

    Ok(Json(rows))
}

async fn find_similar_players(
    State(state): State<AppState>,
    Path(player_id): Path<i32>,
    Query(query): Query<ScoutingQuery>,
) -> Result<Json<Vec<SimilarPlayerMatch>>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected.".to_string(),
        ));
    };

    let limit = query.limit.unwrap_or(5).min(20);
    let rows = scouting::get_similar_players(pool, player_id, limit)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Similarity query failed: {e}")))?;

    Ok(Json(rows))
}

async fn get_player_ai_dossier(
    State(state): State<AppState>,
    Path(player_id): Path<i32>,
) -> Result<Json<PlayerAiDossierResponse>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected.".to_string(),
        ));
    };

    let dossier = ai_scout::generate_player_dossier(pool, player_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("AI dossier failed: {e}")))?;

    match dossier {
        Some(d) => Ok(Json(d)),
        None => Err((StatusCode::NOT_FOUND, format!("Player {player_id} not found"))),
    }
}

async fn query_ai_scouting_assistant(
    State(state): State<AppState>,
    Json(payload): Json<AssistantPromptRequest>,
) -> Result<Json<AssistantQueryResponse>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected.".to_string(),
        ));
    };

    if payload.prompt.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Prompt cannot be empty.".to_string()));
    }

    let result = ai_scout::run_assistant_query(pool, payload.prompt.trim())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Assistant query failed: {e}")))?;

    Ok(Json(result))
}

async fn get_match_shots_from_db(
    State(state): State<AppState>,
    Path(match_id): Path<i32>,
) -> Result<Json<Vec<PitchShotEvent>>, (StatusCode, String)> {
    let Some(pool) = &state.db else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "PostgreSQL is not connected.".to_string(),
        ));
    };

    let shots = sqlx::query_as::<_, PitchShotEvent>(
        r#"
        SELECT
            p.name AS player_name,
            t.name AS team_name,
            e.minute,
            e.location_x,
            e.location_y,
            e.end_x,
            e.end_y,
            e.xg,
            e.outcome
        FROM match_events e
        LEFT JOIN players p ON p.id = e.player_id
        JOIN teams t ON t.id = e.team_id
        WHERE e.match_id = $1
          AND e.event_type = 'Shot'
          AND e.period <= 4
          AND e.location_x IS NOT NULL
          AND e.location_y IS NOT NULL
        ORDER BY e.period ASC, e.minute ASC, e.second ASC
        "#,
    )
    .bind(match_id)
    .fetch_all(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Shots query failed: {e}")))?;

    Ok(Json(shots))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "openscout_core=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db = match std::env::var("DATABASE_URL") {
        Ok(url) => match PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(&url)
            .await
        {
            Ok(pool) => {
                sqlx::migrate!("./migrations").run(&pool).await?;
                tracing::info!("Connected to PostgreSQL and applied migrations");
                Some(pool)
            }
            Err(err) => {
                tracing::warn!("PostgreSQL unavailable ({err}); running in stateless API mode");
                None
            }
        },
        Err(_) => {
            tracing::warn!("DATABASE_URL not set; running in stateless API mode");
            None
        }
    };

    let app = build_router(AppState { db });
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("OpenScout Rust Core listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_health_endpoint() {
        let app = build_router(AppState { db: None });
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(text.contains("openscout-core-rust"));
    }
}

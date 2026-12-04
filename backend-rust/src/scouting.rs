use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScoutedPlayerMetrics {
    pub player_id: i32,
    pub player_name: String,
    pub primary_position: Option<String>,
    pub team_name: String,
    pub matches_played: i64,
    pub shots: i64,
    pub goals: i64,
    pub total_xg: f64,
    pub passes_attempted: i64,
    pub passes_completed: i64,
    pub pass_accuracy_pct: f64,
    pub final_third_entries: i64,
    pub xg_percentile: f64,
    pub pass_acc_percentile: f64,
    pub progression_percentile: f64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SimilarPlayerMatch {
    pub player_id: i32,
    pub player_name: String,
    pub team_name: String,
    pub total_xg: f64,
    pub pass_accuracy_pct: f64,
    pub final_third_entries: i64,
    pub similarity_score: f64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PlayerSpatialProfile {
    pub box_shots: i64,
    pub outside_box_shots: i64,
    pub avg_shot_distance: f64,
    pub progressive_passes: i64,
    pub progressive_carries: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutFilter {
    pub min_passes: i64,
    pub min_xg: f64,
    pub min_pass_acc: f64,
    pub min_final_third: i64,
    pub search_term: Option<String>,
    pub sort_by: String,
    pub limit: i64,
}

impl Default for ScoutFilter {
    fn default() -> Self {
        Self {
            min_passes: 10,
            min_xg: 0.0,
            min_pass_acc: 0.0,
            min_final_third: 0,
            search_term: None,
            sort_by: "xg".to_string(),
            limit: 25,
        }
    }
}

/// Query aggregated scouting leaderboards with PostgreSQL CTEs, PERCENT_RANK(), and dynamic filters.
pub async fn query_scouted_players(
    pool: &PgPool,
    filter: &ScoutFilter,
) -> anyhow::Result<Vec<ScoutedPlayerMetrics>> {
    let search_pattern = filter
        .search_term
        .as_ref()
        .map(|s| format!("%{}%", s.trim().to_lowercase()));
    let sort_mode = match filter.sort_by.as_str() {
        "pass_accuracy" => "pass_accuracy",
        "progression" => "progression",
        "goals" => "goals",
        _ => "xg",
    };

    let rows = sqlx::query_as::<_, ScoutedPlayerMetrics>(
        r#"
        WITH player_agg AS (
            SELECT
                p.id AS player_id,
                p.name AS player_name,
                p.primary_position,
                MAX(t.name) AS team_name,
                COUNT(DISTINCT e.match_id) AS matches_played,
                COUNT(*) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4) AS shots,
                COUNT(*) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4 AND e.outcome = 'Goal') AS goals,
                COALESCE(SUM(e.xg) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4), 0.0) AS total_xg,
                COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4) AS passes_attempted,
                COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4 AND e.outcome IS NULL) AS passes_completed,
                COUNT(*) FILTER (
                    WHERE e.event_type IN ('Pass', 'Carry')
                      AND e.period <= 4
                      AND e.location_x < 80.0
                      AND e.end_x >= 80.0
                ) AS final_third_entries
            FROM match_events e
            JOIN players p ON p.id = e.player_id
            JOIN teams t ON t.id = e.team_id
            GROUP BY p.id, p.name, p.primary_position
            HAVING COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4) >= $1
        ),
        enriched AS (
            SELECT
                *,
                CASE
                    WHEN passes_attempted > 0
                    THEN ROUND((passes_completed::numeric / passes_attempted::numeric) * 100.0, 1)::float8
                    ELSE 0.0
                END AS pass_accuracy_pct
            FROM player_agg
        ),
        ranked AS (
            SELECT
                player_id,
                player_name,
                primary_position,
                team_name,
                matches_played,
                shots,
                goals,
                ROUND(total_xg::numeric, 3)::float8 AS total_xg,
                passes_attempted,
                passes_completed,
                pass_accuracy_pct,
                final_third_entries,
                ROUND((PERCENT_RANK() OVER (ORDER BY total_xg) * 100.0)::numeric, 1)::float8 AS xg_percentile,
                ROUND((PERCENT_RANK() OVER (ORDER BY pass_accuracy_pct) * 100.0)::numeric, 1)::float8 AS pass_acc_percentile,
                ROUND((PERCENT_RANK() OVER (ORDER BY final_third_entries) * 100.0)::numeric, 1)::float8 AS progression_percentile
            FROM enriched
        )
        SELECT *
        FROM ranked
        WHERE total_xg >= $2
          AND pass_accuracy_pct >= $3
          AND final_third_entries >= $4
          AND (
              $5::text IS NULL
              OR LOWER(player_name) LIKE $5
              OR LOWER(team_name) LIKE $5
              OR LOWER(COALESCE(primary_position, '')) LIKE $5
          )
        ORDER BY
            CASE WHEN $6 = 'pass_accuracy' THEN pass_accuracy_pct END DESC,
            CASE WHEN $6 = 'progression' THEN final_third_entries END DESC,
            CASE WHEN $6 = 'goals' THEN goals END DESC,
            total_xg DESC,
            final_third_entries DESC
        LIMIT $7
        "#,
    )
    .bind(filter.min_passes)
    .bind(filter.min_xg)
    .bind(filter.min_pass_acc)
    .bind(filter.min_final_third)
    .bind(search_pattern)
    .bind(sort_mode)
    .bind(filter.limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Fetch a single player's percentile metrics from the full cohort.
pub async fn get_player_metrics(
    pool: &PgPool,
    player_id: i32,
) -> anyhow::Result<Option<ScoutedPlayerMetrics>> {
    let all = query_scouted_players(
        pool,
        &ScoutFilter {
            min_passes: 1,
            limit: 500,
            ..Default::default()
        },
    )
    .await?;
    Ok(all.into_iter().find(|p| p.player_id == player_id))
}

/// Compute spatial shot-zone and progressive action counts directly in PostgreSQL.
pub async fn get_player_spatial_profile(
    pool: &PgPool,
    player_id: i32,
) -> anyhow::Result<PlayerSpatialProfile> {
    let row = sqlx::query_as::<_, PlayerSpatialProfile>(
        r#"
        SELECT
            COUNT(*) FILTER (
                WHERE event_type = 'Shot' AND period <= 4
                  AND location_x >= 102.0 AND location_y BETWEEN 18.0 AND 62.0
            ) AS box_shots,
            COUNT(*) FILTER (
                WHERE event_type = 'Shot' AND period <= 4
                  AND (location_x < 102.0 OR location_y NOT BETWEEN 18.0 AND 62.0)
            ) AS outside_box_shots,
            COALESCE(
                ROUND(
                    AVG(SQRT(POWER(120.0 - location_x, 2) + POWER(40.0 - location_y, 2)))
                    FILTER (WHERE event_type = 'Shot' AND period <= 4 AND location_x IS NOT NULL)::numeric,
                    1
                )::float8,
                0.0
            ) AS avg_shot_distance,
            COUNT(*) FILTER (
                WHERE event_type = 'Pass' AND period <= 4 AND outcome IS NULL
                  AND end_x - location_x >= 10.0 AND location_x >= 40.0
            ) AS progressive_passes,
            COUNT(*) FILTER (
                WHERE event_type = 'Carry' AND period <= 4
                  AND end_x - location_x >= 10.0
            ) AS progressive_carries
        FROM match_events
        WHERE player_id = $1
        "#,
    )
    .bind(player_id)
    .fetch_one(pool)
    .await?;

    Ok(row)
}

/// Find stylistically similar players using normalized Euclidean distance across per-match rates in SQL.
pub async fn get_similar_players(
    pool: &PgPool,
    target_player_id: i32,
    limit: i64,
) -> anyhow::Result<Vec<SimilarPlayerMatch>> {
    let rows = sqlx::query_as::<_, SimilarPlayerMatch>(
        r#"
        WITH player_rates AS (
            SELECT
                p.id AS player_id,
                p.name AS player_name,
                MAX(t.name) AS team_name,
                GREATEST(COUNT(DISTINCT e.match_id), 1)::float8 AS matches,
                COALESCE(SUM(e.xg) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4), 0.0) AS total_xg,
                CASE
                    WHEN COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4) > 0
                    THEN (COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4 AND e.outcome IS NULL)::float8
                          / COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4)::float8) * 100.0
                    ELSE 0.0
                END AS pass_accuracy_pct,
                COUNT(*) FILTER (
                    WHERE e.event_type IN ('Pass', 'Carry')
                      AND e.period <= 4
                      AND e.location_x < 80.0
                      AND e.end_x >= 80.0
                ) AS final_third_entries
            FROM match_events e
            JOIN players p ON p.id = e.player_id
            JOIN teams t ON t.id = e.team_id
            GROUP BY p.id, p.name
            HAVING COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4) >= 10
        ),
        normalized AS (
            SELECT
                player_id,
                player_name,
                team_name,
                total_xg,
                pass_accuracy_pct,
                final_third_entries,
                (total_xg / matches) / GREATEST(STDDEV_POP(total_xg / matches) OVER (), 0.001) AS z_xg,
                pass_accuracy_pct / GREATEST(STDDEV_POP(pass_accuracy_pct) OVER (), 0.001) AS z_pass,
                (final_third_entries::float8 / matches) / GREATEST(STDDEV_POP(final_third_entries::float8 / matches) OVER (), 0.001) AS z_prog
            FROM player_rates
        ),
        target AS (
            SELECT * FROM normalized WHERE player_id = $1
        )
        SELECT
            n.player_id,
            n.player_name,
            n.team_name,
            ROUND(n.total_xg::numeric, 3)::float8 AS total_xg,
            ROUND(n.pass_accuracy_pct::numeric, 1)::float8 AS pass_accuracy_pct,
            n.final_third_entries,
            ROUND(
                (100.0 / (1.0 + SQRT(
                    POWER(n.z_xg - t.z_xg, 2) +
                    POWER(n.z_pass - t.z_pass, 2) +
                    POWER(n.z_prog - t.z_prog, 2)
                )))::numeric,
                1
            )::float8 AS similarity_score
        FROM normalized n
        CROSS JOIN target t
        WHERE n.player_id <> t.player_id
        ORDER BY similarity_score DESC
        LIMIT $2
        "#,
    )
    .bind(target_player_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

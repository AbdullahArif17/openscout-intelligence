use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Debug, Serialize, FromRow)]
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

#[derive(Debug, Serialize, FromRow)]
pub struct SimilarPlayerMatch {
    pub player_id: i32,
    pub player_name: String,
    pub team_name: String,
    pub total_xg: f64,
    pub pass_accuracy_pct: f64,
    pub final_third_entries: i64,
    pub similarity_score: f64,
}

/// Query aggregated scouting leaderboards with PostgreSQL CTEs and PERCENT_RANK() window functions.
pub async fn get_scouted_players(
    pool: &PgPool,
    min_passes: i64,
    limit: i64,
) -> anyhow::Result<Vec<ScoutedPlayerMetrics>> {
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
        )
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
        ORDER BY total_xg DESC, final_third_entries DESC
        LIMIT $2
        "#,
    )
    .bind(min_passes)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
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

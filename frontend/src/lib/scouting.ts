import { neon } from "@neondatabase/serverless";

export function getSql() {
  const url = process.env.DATABASE_URL;
  if (!url) {
    throw new Error("DATABASE_URL is not configured");
  }
  return neon(url);
}

export interface ScoutedPlayerMetrics {
  player_id: number;
  player_name: string;
  primary_position: string | null;
  team_name: string;
  matches_played: number;
  shots: number;
  goals: number;
  total_xg: number;
  passes_attempted: number;
  passes_completed: number;
  pass_accuracy_pct: number;
  final_third_entries: number;
  xg_percentile: number;
  pass_acc_percentile: number;
  progression_percentile: number;
}

export interface ScoutFilter {
  min_passes: number;
  min_xg: number;
  min_pass_acc: number;
  min_final_third: number;
  search_term: string | null;
  sort_by: string;
  limit: number;
}

export async function queryScoutedPlayers(filter: Partial<ScoutFilter> = {}): Promise<ScoutedPlayerMetrics[]> {
  const sql = getSql();
  const minPasses = filter.min_passes ?? 10;
  const minXg = filter.min_xg ?? 0;
  const minPassAcc = filter.min_pass_acc ?? 0;
  const minFinalThird = filter.min_final_third ?? 0;
  const searchPattern = filter.search_term ? `%${filter.search_term.trim().toLowerCase()}%` : null;
  const sortMode = ["pass_accuracy", "progression", "goals"].includes(filter.sort_by ?? "")
    ? filter.sort_by!
    : "xg";
  const limit = Math.min(Math.max(filter.limit ?? 25, 1), 100);

  const rows = await sql`
    WITH player_agg AS (
      SELECT
        p.id AS player_id,
        p.name AS player_name,
        p.primary_position,
        MAX(t.name) AS team_name,
        COUNT(DISTINCT e.match_id)::int AS matches_played,
        COUNT(*) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4)::int AS shots,
        COUNT(*) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4 AND e.outcome = 'Goal')::int AS goals,
        COALESCE(SUM(e.xg) FILTER (WHERE e.event_type = 'Shot' AND e.period <= 4), 0.0)::float8 AS total_xg,
        COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4)::int AS passes_attempted,
        COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4 AND e.outcome IS NULL)::int AS passes_completed,
        COUNT(*) FILTER (
          WHERE e.event_type IN ('Pass', 'Carry')
            AND e.period <= 4
            AND e.location_x < 80.0
            AND e.end_x >= 80.0
        )::int AS final_third_entries
      FROM match_events e
      JOIN players p ON p.id = e.player_id
      JOIN teams t ON t.id = e.team_id
      GROUP BY p.id, p.name, p.primary_position
      HAVING COUNT(*) FILTER (WHERE e.event_type = 'Pass' AND e.period <= 4) >= ${minPasses}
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
    WHERE total_xg >= ${minXg}
      AND pass_accuracy_pct >= ${minPassAcc}
      AND final_third_entries >= ${minFinalThird}
      AND (
        ${searchPattern}::text IS NULL
        OR LOWER(player_name) LIKE ${searchPattern}
        OR LOWER(team_name) LIKE ${searchPattern}
        OR LOWER(COALESCE(primary_position, '')) LIKE ${searchPattern}
      )
    ORDER BY
      CASE WHEN ${sortMode} = 'pass_accuracy' THEN pass_accuracy_pct END DESC,
      CASE WHEN ${sortMode} = 'progression' THEN final_third_entries END DESC,
      CASE WHEN ${sortMode} = 'goals' THEN goals END DESC,
      total_xg DESC,
      final_third_entries DESC
    LIMIT ${limit}
  `;

  return rows as unknown as ScoutedPlayerMetrics[];
}

export async function getSimilarPlayers(targetPlayerId: number, limit = 5) {
  const sql = getSql();
  const safeLimit = Math.min(Math.max(limit, 1), 20);
  const rows = await sql`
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
        )::int AS final_third_entries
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
      SELECT * FROM normalized WHERE player_id = ${targetPlayerId}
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
    LIMIT ${safeLimit}
  `;
  return rows;
}

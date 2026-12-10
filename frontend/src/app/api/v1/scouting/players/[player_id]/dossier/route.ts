import { NextRequest, NextResponse } from "next/server";
import { getSimilarPlayers, getSql, queryScoutedPlayers, ScoutedPlayerMetrics } from "@/lib/scouting";

function buildDeterministicDossier(
  player: ScoutedPlayerMetrics,
  spatial: {
    box_shots: number;
    outside_box_shots: number;
    avg_shot_distance: number;
    progressive_passes: number;
    progressive_carries: number;
  },
  similar: Array<{ player_name: string }>
) {
  const archetype =
    player.xg_percentile >= 80 && player.progression_percentile >= 70
      ? "High-Threat Ball Progressor & Finisher"
      : player.xg_percentile >= 75
      ? "Penalty-Box Goal Threat"
      : player.progression_percentile >= 75 && player.pass_acc_percentile >= 65
      ? "Progressive Playmaker & Zone-14 Connector"
      : player.pass_acc_percentile >= 80
      ? "High-Retention Tempo Controller"
      : "Balanced Rotational Contributor";

  const xgDiff = player.goals - player.total_xg;
  const finishingNote =
    xgDiff >= 0.3
      ? `Outperformed expected goals by +${xgDiff.toFixed(2)} (${player.goals}G from ${player.total_xg.toFixed(2)} xG), indicating clinical finishing.`
      : xgDiff <= -0.3
      ? `Underperformed expected goals by ${xgDiff.toFixed(2)} (${player.goals}G from ${player.total_xg.toFixed(2)} xG); generating high-value shots with finishing regression upside.`
      : `Converting inline with expected shot quality (${player.goals}G from ${player.total_xg.toFixed(2)} xG).`;

  const strengths: string[] = [];
  if (player.xg_percentile >= 70) {
    strengths.push(
      `Ranks at the ${player.xg_percentile}th percentile in cumulative xG (${player.total_xg.toFixed(2)} across ${player.matches_played} match(es), ${spatial.box_shots} inside-box shots).`
    );
  }
  if (player.progression_percentile >= 65 || spatial.progressive_passes >= 4) {
    strengths.push(
      `Strong territorial progression: ${player.final_third_entries} final-third entries (${player.progression_percentile}th percentile) with ${spatial.progressive_passes} progressive passes and ${spatial.progressive_carries} progressive carries.`
    );
  }
  if (player.pass_accuracy_pct >= 80) {
    strengths.push(
      `Reliable ball retention at ${player.pass_accuracy_pct.toFixed(1)}% completion (${player.passes_completed}/${player.passes_attempted} passes).`
    );
  }
  if (strengths.length === 0) {
    strengths.push(
      `Consistent two-way involvement: ${player.passes_attempted} passes attempted at ${player.pass_accuracy_pct.toFixed(1)}% accuracy with ${player.final_third_entries} final-third entries.`
    );
  }

  const development_areas: string[] = [];
  if (player.pass_acc_percentile < 45) {
    development_areas.push(
      `Pass security sits in the ${player.pass_acc_percentile}th cohort percentile (${player.pass_accuracy_pct.toFixed(1)}%).`
    );
  } else {
    development_areas.push(
      `Sample size spans ${player.matches_played} ingested match(es); expand multi-match tracking minutes before final valuation.`
    );
  }

  const compClause =
    similar.length > 0
      ? similar
          .slice(0, 2)
          .map((s) => s.player_name)
          .join(" and ")
      : "the top cohort benchmarks";

  return {
    tactical_archetype: archetype,
    executive_summary: `${player.player_name} (${player.team_name}) operates primarily as a ${
      player.primary_position ?? "Outfield Player"
    } and profiles closest statistically to ${compClause}. ${finishingNote}`,
    strengths,
    development_areas,
    ideal_system_fit:
      player.progression_percentile >= 70
        ? "Possession-dominant 4-3-3 or 4-2-3-1 exploiting half-space progression and fast combinations into Zone 14."
        : "Vertical transition or cutback-oriented front three maximizing penalty-box touches.",
    recruitment_verdict:
      player.xg_percentile >= 85 || player.progression_percentile >= 85
        ? "Priority Shortlist — Elite tournament output across primary KPIs."
        : "Monitor & Expand Sample — Solid underlying indicators across observed matches.",
  };
}

export async function GET(
  _req: NextRequest,
  context: { params: Promise<{ player_id: string }> }
) {
  try {
    const { player_id } = await context.params;
    const pid = Number(player_id);
    const all = await queryScoutedPlayers({ min_passes: 1, limit: 100 });
    const player = all.find((p) => p.player_id === pid);
    if (!player) {
      return NextResponse.json({ error: "Player not found" }, { status: 404 });
    }

    const sql = getSql();
    const spatialRows = await sql`
      SELECT
        COUNT(*) FILTER (WHERE event_type = 'Shot' AND period <= 4 AND location_x >= 102.0 AND location_y BETWEEN 18.0 AND 62.0)::int AS box_shots,
        COUNT(*) FILTER (WHERE event_type = 'Shot' AND period <= 4 AND (location_x < 102.0 OR location_y NOT BETWEEN 18.0 AND 62.0))::int AS outside_box_shots,
        COALESCE(ROUND(AVG(SQRT(POWER(120.0 - location_x, 2) + POWER(40.0 - location_y, 2))) FILTER (WHERE event_type = 'Shot' AND period <= 4 AND location_x IS NOT NULL)::numeric, 1)::float8, 0.0) AS avg_shot_distance,
        COUNT(*) FILTER (WHERE event_type = 'Pass' AND period <= 4 AND outcome IS NULL AND end_x - location_x >= 10.0 AND location_x >= 40.0)::int AS progressive_passes,
        COUNT(*) FILTER (WHERE event_type = 'Carry' AND period <= 4 AND end_x - location_x >= 10.0)::int AS progressive_carries
      FROM match_events
      WHERE player_id = ${pid}
    `;
    const spatial = spatialRows[0] as {
      box_shots: number;
      outside_box_shots: number;
      avg_shot_distance: number;
      progressive_passes: number;
      progressive_carries: number;
    };

    const similar = (await getSimilarPlayers(pid, 3)) as Array<{ player_name: string }>;
    const report = buildDeterministicDossier(player, spatial, similar);

    return NextResponse.json({
      player,
      spatial,
      similar_players: similar,
      report,
      source: "sql_deterministic_scout",
    });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Dossier error" },
      { status: 500 }
    );
  }
}

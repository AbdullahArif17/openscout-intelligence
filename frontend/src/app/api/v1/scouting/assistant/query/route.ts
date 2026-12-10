import { NextRequest, NextResponse } from "next/server";
import { queryScoutedPlayers, ScoutFilter } from "@/lib/scouting";

function parseBriefHeuristic(brief: string): ScoutFilter {
  const lower = brief.toLowerCase();
  const filter: ScoutFilter = {
    min_passes: 10,
    min_xg: 0,
    min_pass_acc: 0,
    min_final_third: 0,
    search_term: null,
    sort_by: "xg",
    limit: 10,
  };

  for (const token of lower.split(/[^0-9.]+/)) {
    const num = Number(token);
    if (!token || Number.isNaN(num)) continue;
    if (lower.includes("pass") && num >= 50 && num <= 100) {
      filter.min_pass_acc = num;
    } else if (lower.includes("xg") && num >= 0.05 && num <= 10) {
      filter.min_xg = num;
    } else if ((lower.includes("final") || lower.includes("progress")) && num >= 1 && num <= 50) {
      filter.min_final_third = Math.floor(num);
    }
  }

  for (const kw of ["midfield", "wing", "forward", "spain", "england", "france", "argentina"]) {
    if (lower.includes(kw)) {
      filter.search_term = kw;
      break;
    }
  }

  if (lower.includes("progress") || lower.includes("final-third") || lower.includes("final third") || lower.includes("creative")) {
    filter.sort_by = "progression";
  } else if (lower.includes("pass accuracy") || lower.includes("retention")) {
    filter.sort_by = "pass_accuracy";
  } else if (lower.includes("goal") || lower.includes("clinical") || lower.includes("finish")) {
    filter.sort_by = "goals";
  }

  return filter;
}

export async function POST(req: NextRequest) {
  try {
    const body = await req.json();
    const prompt = String(body?.prompt ?? "").trim();
    if (!prompt) {
      return NextResponse.json({ error: "Prompt cannot be empty" }, { status: 400 });
    }

    const parsed_criteria = parseBriefHeuristic(prompt);
    const candidates = await queryScoutedPlayers(parsed_criteria);
    const tactical_verdict =
      candidates.length === 0
        ? "No players matched all combined thresholds in the current PostgreSQL dataset."
        : `Matched ${candidates.length} players from PostgreSQL. Lead candidate is ${candidates[0].player_name} (${candidates[0].team_name}) with ${candidates[0].total_xg.toFixed(2)} xG (${candidates[0].xg_percentile}th %ile), ${candidates[0].pass_accuracy_pct.toFixed(1)}% pass accuracy, and ${candidates[0].final_third_entries} final-third entries.`;

    return NextResponse.json({
      prompt,
      parsed_criteria,
      candidates,
      tactical_verdict,
      source: "sql_query_planner",
    });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Assistant query error" },
      { status: 500 }
    );
  }
}

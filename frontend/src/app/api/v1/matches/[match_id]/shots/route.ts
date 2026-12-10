import { NextRequest, NextResponse } from "next/server";
import { getSql } from "@/lib/scouting";

export async function GET(
  _req: NextRequest,
  context: { params: Promise<{ match_id: string }> }
) {
  try {
    const { match_id } = await context.params;
    const sql = getSql();
    const rows = await sql`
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
      WHERE e.match_id = ${Number(match_id)}
        AND e.event_type = 'Shot'
        AND e.period <= 4
        AND e.location_x IS NOT NULL
        AND e.location_y IS NOT NULL
      ORDER BY e.period ASC, e.minute ASC, e.second ASC
    `;
    return NextResponse.json(rows);
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Shots query error" },
      { status: 500 }
    );
  }
}

import { NextRequest, NextResponse } from "next/server";
import { queryScoutedPlayers } from "@/lib/scouting";

export async function GET(req: NextRequest) {
  try {
    const sp = req.nextUrl.searchParams;
    const minPasses = Number(sp.get("min_passes") ?? "10");
    const limit = Number(sp.get("limit") ?? "25");
    const rows = await queryScoutedPlayers({ min_passes: minPasses, limit });
    return NextResponse.json(rows);
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Database error" },
      { status: 500 }
    );
  }
}

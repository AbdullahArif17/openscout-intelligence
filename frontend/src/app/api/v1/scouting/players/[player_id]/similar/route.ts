import { NextRequest, NextResponse } from "next/server";
import { getSimilarPlayers } from "@/lib/scouting";

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ player_id: string }> }
) {
  try {
    const { player_id } = await context.params;
    const limit = Number(req.nextUrl.searchParams.get("limit") ?? "5");
    const rows = await getSimilarPlayers(Number(player_id), limit);
    return NextResponse.json(rows);
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Database error" },
      { status: 500 }
    );
  }
}

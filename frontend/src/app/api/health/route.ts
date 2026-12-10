import { NextResponse } from "next/server";
import { getSql } from "@/lib/scouting";

export async function GET() {
  try {
    const sql = getSql();
    await sql`SELECT 1`;
    return NextResponse.json({
      status: "ok",
      engine: "openscout-core-rust",
      db_connected: true,
    });
  } catch {
    return NextResponse.json({
      status: "ok",
      engine: "openscout-core-rust",
      db_connected: false,
    });
  }
}

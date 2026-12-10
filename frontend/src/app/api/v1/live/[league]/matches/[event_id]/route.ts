import { NextRequest, NextResponse } from "next/server";

export async function GET(
  _req: NextRequest,
  context: { params: Promise<{ league: string; event_id: string }> }
) {
  try {
    const { league, event_id } = await context.params;
    const url = `https://site.api.espn.com/apis/site/v2/sports/soccer/${encodeURIComponent(league)}/summary?event=${encodeURIComponent(event_id)}`;
    const res = await fetch(url, { next: { revalidate: 120 } });
    if (!res.ok) {
      return NextResponse.json({ error: "Live feed fetch failed" }, { status: 502 });
    }
    const raw = await res.json();
    const comp = raw?.header?.competitions?.[0];
    const match_date = comp?.date ?? "";

    const homeAwayMap = new Map<string, { home_away: string; score: string }>();
    for (const c of comp?.competitors ?? []) {
      homeAwayMap.set(c.team.displayName, {
        home_away: c.homeAway,
        score: c.score ?? "0",
      });
    }

    const teams = (raw?.boxscore?.teams ?? []).map((bt: { team: { displayName: string }; statistics?: Array<{ name: string; displayValue?: string }> }) => {
      const name = bt.team.displayName;
      const meta = homeAwayMap.get(name) ?? { home_away: "unknown", score: "0" };
      const stats: Record<string, string> = {};
      for (const st of bt.statistics ?? []) {
        if (st.displayValue !== undefined) stats[st.name] = st.displayValue;
      }
      return { team_name: name, home_away: meta.home_away, score: meta.score, stats };
    });

    const top_players: Array<{
      player_name: string;
      team_name: string;
      shots: number;
      shots_on_target: number;
      goals: number;
      assists: number;
    }> = [];

    for (const r of raw?.rosters ?? []) {
      const team_name = r.team.displayName;
      for (const p of r.roster ?? []) {
        let shots = 0,
          shots_on_target = 0,
          goals = 0,
          assists = 0;
        for (const st of p.stats ?? []) {
          const v = Math.floor(Number(st.value ?? 0));
          if (st.name === "totalShots") shots = v;
          else if (st.name === "shotsOnTarget") shots_on_target = v;
          else if (st.name === "totalGoals") goals = v;
          else if (st.name === "goalAssists") assists = v;
        }
        if (shots > 0 || goals > 0 || assists > 0) {
          top_players.push({
            player_name: p.athlete.displayName,
            team_name,
            shots,
            shots_on_target,
            goals,
            assists,
          });
        }
      }
    }

    top_players.sort(
      (a, b) => b.goals * 3 + b.assists * 2 - (a.goals * 3 + a.assists * 2) || b.shots - a.shots
    );

    return NextResponse.json({
      league,
      event_id,
      match_date,
      teams,
      top_players,
    });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : "Live feed error" },
      { status: 500 }
    );
  }
}

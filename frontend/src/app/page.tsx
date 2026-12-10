"use client";

import React, { useEffect, useState } from "react";
import { Activity, Bot, Database, Radar, Search, Sparkles } from "lucide-react";
import { PitchShotMap, ShotPoint } from "@/components/PitchShotMap";
import { AiScoutAssistant } from "@/components/AiScoutAssistant";

const API_BASE = process.env.NEXT_PUBLIC_API_URL ?? "";

interface HealthState {
  status: string;
  engine: string;
  db_connected: boolean;
}

interface ScoutedPlayer {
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

interface SimilarPlayer {
  player_id: number;
  player_name: string;
  team_name: string;
  total_xg: number;
  pass_accuracy_pct: number;
  final_third_entries: number;
  similarity_score: number;
}

interface LiveMatchReport {
  league: string;
  event_id: string;
  match_date: string;
  teams: {
    team_name: string;
    home_away: string;
    score: string;
    stats: Record<string, string>;
  }[];
  top_players: {
    player_name: string;
    team_name: string;
    shots: number;
    shots_on_target: number;
    goals: number;
    assists: number;
  }[];
}

const LIVE_FIXTURES = [
  { label: "UCL: Real Madrid 5-1 PSV (Nov 24, 2026)", league: "uefa.champions", id: "401915298" },
  { label: "EPL: Liverpool 4-0 Man Utd (Nov 22, 2026)", league: "eng.1", id: "401878755" },
  { label: "UCL: Lille 2-1 Bayern Munich (Nov 25, 2026)", league: "uefa.champions", id: "401915377" },
];

const PITCH_MATCHES = [
  { label: "Euro 2024 Final: Spain 2-1 England", id: 3943043 },
  { label: "World Cup 2022 Final: Argentina 3-3 France", id: 3869685 },
];

interface PlayerDossier {
  spatial: {
    box_shots: number;
    outside_box_shots: number;
    avg_shot_distance: number;
    progressive_passes: number;
    progressive_carries: number;
  };
  report: {
    tactical_archetype: string;
    executive_summary: string;
    strengths: string[];
    development_areas: string[];
    ideal_system_fit: string;
    recruitment_verdict: string;
  };
  source: string;
}

export default function OpenScoutDashboard() {
  const [tab, setTab] = useState<"scouting" | "pitch" | "live" | "assistant">("scouting");
  const [health, setHealth] = useState<HealthState | null>(null);
  const [players, setPlayers] = useState<ScoutedPlayer[]>([]);
  const [search, setSearch] = useState("");
  const [selectedPlayer, setSelectedPlayer] = useState<ScoutedPlayer | null>(null);
  const [similarPlayers, setSimilarPlayers] = useState<SimilarPlayer[]>([]);
  const [dossier, setDossier] = useState<PlayerDossier | null>(null);
  const [dossierLoading, setDossierLoading] = useState(false);
  const [pitchMatchId, setPitchMatchId] = useState<number>(3943043);
  const [shots, setShots] = useState<ShotPoint[]>([]);
  const [liveIdx, setLiveIdx] = useState<number>(0);
  const [liveReport, setLiveReport] = useState<LiveMatchReport | null>(null);
  const [loading, setLoading] = useState<boolean>(false);

  useEffect(() => {
    fetch(`${API_BASE ? `${API_BASE}/health` : "/api/health"}`)
      .then((r) => r.json())
      .then(setHealth)
      .catch(() => setHealth(null));

    fetch(`${API_BASE}/api/v1/scouting/players?min_passes=15&limit=50`)
      .then((r) => (r.ok ? r.json() : []))
      .then((rows: ScoutedPlayer[]) => {
        setPlayers(rows);
        if (rows.length > 0) setSelectedPlayer(rows[0]);
      })
      .catch(() => setPlayers([]));
  }, []);

  useEffect(() => {
    if (!selectedPlayer) return;
    setDossier(null);
    setDossierLoading(true);
    fetch(`${API_BASE}/api/v1/scouting/players/${selectedPlayer.player_id}/similar?limit=5`)
      .then((r) => (r.ok ? r.json() : []))
      .then(setSimilarPlayers)
      .catch(() => setSimilarPlayers([]));

    fetch(`${API_BASE}/api/v1/scouting/players/${selectedPlayer.player_id}/dossier`)
      .then((r) => (r.ok ? r.json() : null))
      .then(setDossier)
      .catch(() => setDossier(null))
      .finally(() => setDossierLoading(false));
  }, [selectedPlayer]);

  useEffect(() => {
    if (tab !== "pitch") return;
    setLoading(true);
    fetch(`${API_BASE}/api/v1/matches/${pitchMatchId}/shots`)
      .then((r) => (r.ok ? r.json() : []))
      .then(setShots)
      .catch(() => setShots([]))
      .finally(() => setLoading(false));
  }, [tab, pitchMatchId]);

  useEffect(() => {
    if (tab !== "live") return;
    const fx = LIVE_FIXTURES[liveIdx];
    setLoading(true);
    fetch(`${API_BASE}/api/v1/live/${fx.league}/matches/${fx.id}`)
      .then((r) => (r.ok ? r.json() : null))
      .then(setLiveReport)
      .catch(() => setLiveReport(null))
      .finally(() => setLoading(false));
  }, [tab, liveIdx]);

  const filteredPlayers = players.filter(
    (p) =>
      p.player_name.toLowerCase().includes(search.toLowerCase()) ||
      p.team_name.toLowerCase().includes(search.toLowerCase())
  );

  return (
    <main className="max-w-7xl mx-auto px-4 sm:px-6 py-8 space-y-6">
      {/* Top Tactical Header */}
      <header className="flex flex-wrap items-center justify-between gap-4 border-b border-slate-800/80 pb-5">
        <div>
          <div className="flex items-center gap-2.5">
            <Radar className="w-6 h-6 text-sky-400" />
            <h1 className="text-2xl font-bold tracking-tight text-slate-50">
              OpenScout Intelligence
            </h1>
            <span className="text-[11px] font-mono px-2 py-0.5 rounded bg-sky-500/15 text-sky-300 border border-sky-500/30">
              RUST CORE + POSTGRESQL 16
            </span>
          </div>
          <p className="text-sm text-slate-400 mt-1">
            High-throughput football scouting, SQL percentile ranking, spatial xG pitch analysis, and live 2026 telemetry.
          </p>
        </div>

        <div className="flex items-center gap-2.5 text-xs font-mono">
          <span
            className={`px-2.5 py-1 rounded-md border flex items-center gap-1.5 ${
              health?.status === "ok"
                ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-300"
                : "bg-rose-500/10 border-rose-500/30 text-rose-300"
            }`}
          >
            <Activity className="w-3.5 h-3.5" />
            {health?.status === "ok" ? "Axum Core: Online" : "Axum Core: Offline"}
          </span>
          <span
            className={`px-2.5 py-1 rounded-md border flex items-center gap-1.5 ${
              health?.db_connected
                ? "bg-sky-500/10 border-sky-500/30 text-sky-300"
                : "bg-amber-500/10 border-amber-500/30 text-amber-300"
            }`}
          >
            <Database className="w-3.5 h-3.5" />
            {health?.db_connected ? "PostgreSQL: Connected" : "PostgreSQL: Disconnected"}
          </span>
        </div>
      </header>

      {/* Navigation Tabs */}
      <nav className="flex flex-wrap gap-2">
        {[
          { id: "scouting", label: "SQL Scouting Leaderboard & Similarity" },
          { id: "assistant", label: "AI Recruitment Scout" },
          { id: "pitch", label: "Interactive 120x80 Shot Map" },
          { id: "live", label: "Live 2026 UCL / EPL Telemetry" },
        ].map((item) => (
          <button
            key={item.id}
            onClick={() => setTab(item.id as "scouting" | "assistant" | "pitch" | "live")}
            className={`px-4 py-2 rounded-lg text-sm font-medium transition flex items-center gap-1.5 ${
              tab === item.id
                ? "bg-sky-500 text-slate-950 font-semibold"
                : "bg-slate-900 text-slate-300 border border-slate-800 hover:bg-slate-800"
            }`}
          >
            {item.id === "assistant" && <Bot className="w-4 h-4" />}
            {item.label}
          </button>
        ))}
      </nav>

      {/* TAB 1: PostgreSQL Scouting Leaderboard */}
      {tab === "scouting" && (
        <section className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          <div className="lg:col-span-2 rounded-xl border border-slate-800 bg-slate-900/60 overflow-hidden">
            <div className="p-4 border-b border-slate-800 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-base font-semibold text-slate-100">
                  PostgreSQL Percentile Scouting Matrix
                </h2>
                <p className="text-xs text-slate-400">
                  Computed via SQL CTEs + PERCENT_RANK() window functions · Click any player for AI dossier &amp; similarity
                </p>
              </div>
              <div className="relative">
                <Search className="w-4 h-4 text-slate-500 absolute left-3 top-2.5" />
                <input
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="Filter player or team..."
                  className="pl-9 pr-3 py-1.5 rounded-md bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-sky-500"
                />
              </div>
            </div>

            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="bg-slate-950/60 text-slate-400 font-mono uppercase">
                  <tr>
                    <th className="px-4 py-3">Player</th>
                    <th className="px-3 py-3">Team</th>
                    <th className="px-3 py-3 text-right">MP</th>
                    <th className="px-3 py-3 text-right">G / Sh</th>
                    <th className="px-3 py-3 text-right">xG (%ile)</th>
                    <th className="px-3 py-3 text-right">Pass %</th>
                    <th className="px-4 py-3 text-right">Final 3rd (%ile)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/70">
                  {filteredPlayers.map((p) => {
                    const isSelected = selectedPlayer?.player_id === p.player_id;
                    return (
                      <tr
                        key={p.player_id}
                        onClick={() => setSelectedPlayer(p)}
                        className={`cursor-pointer transition ${
                          isSelected
                            ? "bg-sky-500/15"
                            : "hover:bg-slate-800/50"
                        }`}
                      >
                        <td className="px-4 py-3 font-medium text-slate-100">
                          <div>{p.player_name}</div>
                          <div className="text-[11px] text-slate-500">
                            {p.primary_position ?? "Outfield"}
                          </div>
                        </td>
                        <td className="px-3 py-3 text-slate-300">{p.team_name}</td>
                        <td className="px-3 py-3 text-right font-mono text-slate-400">
                          {p.matches_played}
                        </td>
                        <td className="px-3 py-3 text-right font-mono text-slate-200">
                          {p.goals} / {p.shots}
                        </td>
                        <td className="px-3 py-3 text-right font-mono">
                          <span className="text-emerald-400 font-semibold">
                            {p.total_xg.toFixed(2)}
                          </span>{" "}
                          <span className="text-slate-500">({p.xg_percentile}%)</span>
                        </td>
                        <td className="px-3 py-3 text-right font-mono text-sky-300">
                          {p.pass_accuracy_pct.toFixed(1)}%
                        </td>
                        <td className="px-4 py-3 text-right font-mono">
                          <span className="text-slate-200">{p.final_third_entries}</span>{" "}
                          <span className="text-slate-500">
                            ({p.progression_percentile}%)
                          </span>
                        </td>
                      </tr>
                    );
                  })}
                  {filteredPlayers.length === 0 && (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-slate-500">
                        No ingested players found. Run competition ingestion into PostgreSQL first.
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>

          {/* Right Panel: Selected Player Profile + SQL Z-Score Similarity */}
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-5">
            {selectedPlayer ? (
              <>
                <div>
                  <div className="text-xs font-mono text-sky-400 uppercase">
                    Selected Scout Profile
                  </div>
                  <h3 className="text-lg font-bold text-slate-50 mt-1">
                    {selectedPlayer.player_name}
                  </h3>
                  <p className="text-xs text-slate-400">
                    {selectedPlayer.team_name} · {selectedPlayer.primary_position ?? "Player"}
                  </p>
                </div>

                <div className="space-y-3 pt-2 border-t border-slate-800">
                  {[
                    { label: "xG Threat Percentile", val: selectedPlayer.xg_percentile, color: "bg-emerald-500" },
                    { label: "Pass Accuracy Percentile", val: selectedPlayer.pass_acc_percentile, color: "bg-sky-500" },
                    { label: "Final-3rd Progression Percentile", val: selectedPlayer.progression_percentile, color: "bg-violet-500" },
                  ].map((bar) => (
                    <div key={bar.label} className="space-y-1">
                      <div className="flex justify-between text-xs">
                        <span className="text-slate-400">{bar.label}</span>
                        <span className="font-mono text-slate-200">{bar.val}%</span>
                      </div>
                      <div className="h-2 rounded-full bg-slate-800 overflow-hidden">
                        <div
                          className={`h-full rounded-full ${bar.color}`}
                          style={{ width: `${bar.val}%` }}
                        />
                      </div>
                    </div>
                  ))}
                </div>

                <div className="pt-3 border-t border-slate-800 space-y-3">
                  <div className="flex items-center gap-1.5 text-xs font-mono text-slate-300 uppercase">
                    <Sparkles className="w-3.5 h-3.5 text-amber-400" />
                    Top 5 Similar Profiles (SQL Z-Score)
                  </div>
                  <div className="space-y-2">
                    {similarPlayers.map((sp) => (
                      <div
                        key={sp.player_id}
                        className="flex items-center justify-between rounded-lg bg-slate-950/70 border border-slate-800/80 px-3 py-2 text-xs"
                      >
                        <div>
                          <div className="font-medium text-slate-200">{sp.player_name}</div>
                          <div className="text-[11px] text-slate-500">
                            {sp.team_name} · {sp.pass_accuracy_pct}% pass
                          </div>
                        </div>
                        <span className="font-mono font-semibold text-emerald-400">
                          {sp.similarity_score}% match
                        </span>
                      </div>
                    ))}
                  </div>
                </div>

                {/* AI Tactical Scout Dossier */}
                <div className="pt-3 border-t border-slate-800 space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-xs font-mono text-sky-300 uppercase">
                      <Bot className="w-3.5 h-3.5" />
                      AI Tactical Scout Dossier
                    </span>
                    {dossier && (
                      <span className="text-[10px] font-mono text-slate-500">
                        {dossier.source}
                      </span>
                    )}
                  </div>
                  {dossierLoading ? (
                    <p className="text-xs text-slate-500">Synthesizing tactical profile...</p>
                  ) : dossier ? (
                    <div className="rounded-lg bg-slate-950/80 border border-slate-800 p-3.5 space-y-2.5 text-xs">
                      <div className="inline-block px-2 py-0.5 rounded bg-sky-500/15 text-sky-300 font-semibold border border-sky-500/30">
                        {dossier.report.tactical_archetype}
                      </div>
                      <p className="text-slate-300 leading-relaxed">
                        {dossier.report.executive_summary}
                      </p>
                      <div className="grid grid-cols-3 gap-1.5 pt-1 text-[11px] font-mono text-slate-400">
                        <div className="bg-slate-900 rounded px-2 py-1">
                          Box Shots: <span className="text-slate-100">{dossier.spatial.box_shots}</span>
                        </div>
                        <div className="bg-slate-900 rounded px-2 py-1">
                          Avg Dist: <span className="text-slate-100">{dossier.spatial.avg_shot_distance}m</span>
                        </div>
                        <div className="bg-slate-900 rounded px-2 py-1">
                          Prog Pass: <span className="text-slate-100">{dossier.spatial.progressive_passes}</span>
                        </div>
                      </div>
                      <ul className="space-y-1 text-slate-300 list-disc pl-4">
                        {dossier.report.strengths.slice(0, 2).map((s, idx) => (
                          <li key={idx}>{s}</li>
                        ))}
                      </ul>
                      <div className="text-[11px] text-emerald-400 font-medium pt-1">
                        {dossier.report.recruitment_verdict}
                      </div>
                    </div>
                  ) : null}
                </div>
              </>
            ) : (
              <p className="text-xs text-slate-400">
                Select a player from the table to inspect percentile rankings and similar profiles.
              </p>
            )}
          </div>
        </section>
      )}

      {/* TAB 2: AI Recruitment Scout Assistant */}
      {tab === "assistant" && <AiScoutAssistant apiBase={API_BASE} />}

      {/* TAB 3: Interactive 120x80 Pitch Shot Map */}
      {tab === "pitch" && (
        <section className="space-y-4">
          <div className="flex flex-wrap gap-2">
            {PITCH_MATCHES.map((m) => (
              <button
                key={m.id}
                onClick={() => setPitchMatchId(m.id)}
                className={`px-3 py-1.5 rounded-md text-xs font-medium border transition ${
                  pitchMatchId === m.id
                    ? "bg-slate-800 border-sky-500 text-sky-300"
                    : "bg-slate-900 border-slate-800 text-slate-400 hover:text-slate-200"
                }`}
              >
                {m.label}
              </button>
            ))}
          </div>
          {loading ? (
            <div className="p-8 text-sm text-slate-400">Loading pitch coordinates from PostgreSQL...</div>
          ) : (
            <PitchShotMap
              shots={shots}
              matchLabel={PITCH_MATCHES.find((m) => m.id === pitchMatchId)?.label ?? "Match"}
            />
          )}
        </section>
      )}

      {/* TAB 3: Live 2026 UCL / EPL Match Center */}
      {tab === "live" && (
        <section className="space-y-5">
          <div className="flex flex-wrap gap-2">
            {LIVE_FIXTURES.map((fx, i) => (
              <button
                key={fx.id}
                onClick={() => setLiveIdx(i)}
                className={`px-3 py-1.5 rounded-md text-xs font-medium border transition ${
                  liveIdx === i
                    ? "bg-slate-800 border-sky-500 text-sky-300"
                    : "bg-slate-900 border-slate-800 text-slate-400 hover:text-slate-200"
                }`}
              >
                {fx.label}
              </button>
            ))}
          </div>

          {loading || !liveReport ? (
            <div className="p-8 text-sm text-slate-400">Fetching live match telemetry via Rust Core...</div>
          ) : (
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-mono text-sky-400 uppercase">
                    {liveReport.league} · {liveReport.match_date.slice(0, 10)}
                  </span>
                  <span className="text-xs font-mono text-slate-500">
                    Event {liveReport.event_id}
                  </span>
                </div>
                <div className="grid grid-cols-2 gap-4">
                  {liveReport.teams.map((t) => (
                    <div
                      key={t.team_name}
                      className="rounded-lg bg-slate-950/70 border border-slate-800 p-4"
                    >
                      <div className="text-xs uppercase text-slate-500 font-mono">
                        {t.home_away}
                      </div>
                      <div className="text-lg font-bold text-slate-100 mt-0.5">
                        {t.team_name}
                      </div>
                      <div className="text-3xl font-mono font-bold text-sky-400 mt-1">
                        {t.score}
                      </div>
                      <div className="mt-3 pt-3 border-t border-slate-800 space-y-1 text-xs font-mono text-slate-300">
                        <div>Possession: {t.stats.possessionPct ?? "—"}%</div>
                        <div>Shots (On Target): {t.stats.totalShots ?? "0"} ({t.stats.shotsOnTarget ?? "0"})</div>
                        <div>Passes: {t.stats.accuratePasses ?? "0"} / {t.stats.totalPasses ?? "0"}</div>
                        <div>Effective Tackles: {t.stats.effectiveTackles ?? "0"}</div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>

              <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
                <h3 className="text-base font-semibold text-slate-100 mb-3">
                  Live Player Shot & Goal Contributions
                </h3>
                <div className="space-y-2">
                  {liveReport.top_players.slice(0, 8).map((p) => (
                    <div
                      key={`${p.team_name}-${p.player_name}`}
                      className="flex items-center justify-between rounded-lg bg-slate-950/70 border border-slate-800/80 px-3.5 py-2.5 text-xs"
                    >
                      <div>
                        <span className="font-semibold text-slate-100">{p.player_name}</span>
                        <span className="text-slate-500 ml-2">({p.team_name})</span>
                      </div>
                      <div className="font-mono flex items-center gap-3">
                        <span className="text-slate-300">
                          {p.shots_on_target}/{p.shots} SOT
                        </span>
                        {p.goals > 0 && (
                          <span className="px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-300 font-bold">
                            {p.goals}G
                          </span>
                        )}
                        {p.assists > 0 && (
                          <span className="px-2 py-0.5 rounded bg-sky-500/20 text-sky-300 font-bold">
                            {p.assists}A
                          </span>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}
        </section>
      )}
    </main>
  );
}

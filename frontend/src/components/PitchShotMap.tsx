"use client";

import React, { useState } from "react";

export interface ShotPoint {
  player_name: string | null;
  team_name: string;
  minute: number;
  location_x: number;
  location_y: number;
  end_x: number | null;
  end_y: number | null;
  xg: number | null;
  outcome: string | null;
}

interface PitchShotMapProps {
  shots: ShotPoint[];
  matchLabel: string;
}

export function PitchShotMap({ shots, matchLabel }: PitchShotMapProps) {
  const [hovered, setHovered] = useState<ShotPoint | null>(null);
  const [teamFilter, setTeamFilter] = useState<string>("ALL");

  const teams = Array.from(new Set(shots.map((s) => s.team_name)));
  const visibleShots =
    teamFilter === "ALL" ? shots : shots.filter((s) => s.team_name === teamFilter);

  return (
    <div className="rounded-xl border border-slate-800 bg-slate-900/70 p-5">
      <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
        <div>
          <h3 className="text-base font-semibold text-slate-100">
            Interactive 120x80 Pitch Shot Map — {matchLabel}
          </h3>
          <p className="text-xs text-slate-400">
            Queried directly from PostgreSQL `match_events` · Circle area scaled by StatsBomb xG
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => setTeamFilter("ALL")}
            className={`px-3 py-1 rounded-md text-xs font-medium transition ${
              teamFilter === "ALL"
                ? "bg-sky-500 text-slate-950"
                : "bg-slate-800 text-slate-300 hover:bg-slate-700"
            }`}
          >
            All ({shots.length})
          </button>
          {teams.map((t) => (
            <button
              key={t}
              onClick={() => setTeamFilter(t)}
              className={`px-3 py-1 rounded-md text-xs font-medium transition ${
                teamFilter === t
                  ? "bg-sky-500 text-slate-950"
                  : "bg-slate-800 text-slate-300 hover:bg-slate-700"
              }`}
            >
              {t}
            </button>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-5 items-start">
        <div className="lg:col-span-2 relative rounded-lg border border-slate-800 bg-[#0b1322] p-3">
          {/* Half-pitch focused on attacking goal (StatsBomb X: 60..120, Y: 0..80) */}
          <svg
            viewBox="58 -2 64 84"
            className="w-full h-auto max-h-[440px]"
            role="img"
            aria-label="Football half-pitch shot map"
          >
            {/* Outer pitch lines */}
            <rect
              x="60"
              y="0"
              width="60"
              height="80"
              fill="#0d172a"
              stroke="#334155"
              strokeWidth="0.45"
            />
            {/* Halfway circle arc */}
            <path
              d="M 60 30 A 10 10 0 0 1 60 50"
              fill="none"
              stroke="#334155"
              strokeWidth="0.4"
            />
            {/* Penalty area */}
            <rect
              x="102"
              y="18"
              width="18"
              height="44"
              fill="none"
              stroke="#334155"
              strokeWidth="0.45"
            />
            {/* 6-yard box */}
            <rect
              x="114"
              y="30"
              width="6"
              height="20"
              fill="none"
              stroke="#334155"
              strokeWidth="0.45"
            />
            {/* Penalty spot */}
            <circle cx="108" cy="40" r="0.45" fill="#475569" />
            {/* Penalty arc */}
            <path
              d="M 102 32.6 A 10 10 0 0 0 102 47.4"
              fill="none"
              stroke="#334155"
              strokeWidth="0.4"
            />
            {/* Goal frame */}
            <rect
              x="120"
              y="36"
              width="1.5"
              height="8"
              fill="none"
              stroke="#64748b"
              strokeWidth="0.5"
            />

            {/* Shot vectors + markers */}
            {visibleShots.map((shot, idx) => {
              const xg = shot.xg ?? 0.03;
              const radius = Math.max(0.75, Math.sqrt(xg) * 2.4);
              const isGoal = shot.outcome === "Goal";
              const isSaved = shot.outcome === "Saved";
              const fill = isGoal
                ? "#10b981"
                : isSaved
                ? "#38bdf8"
                : "#64748b";

              return (
                <g
                  key={`${shot.minute}-${shot.location_x}-${idx}`}
                  className="cursor-pointer"
                  onMouseEnter={() => setHovered(shot)}
                >
                  {isGoal && shot.end_x !== null && shot.end_y !== null && (
                    <line
                      x1={shot.location_x}
                      y1={shot.location_y}
                      x2={shot.end_x}
                      y2={shot.end_y}
                      stroke="#10b981"
                      strokeWidth="0.3"
                      strokeDasharray="0.9 0.7"
                      opacity={0.75}
                    />
                  )}
                  <circle
                    cx={shot.location_x}
                    cy={shot.location_y}
                    r={radius}
                    fill={fill}
                    fillOpacity={isGoal ? 0.92 : 0.65}
                    stroke={isGoal ? "#ecfdf5" : "#e2e8f0"}
                    strokeWidth={isGoal ? "0.35" : "0.2"}
                  />
                </g>
              );
            })}
          </svg>

          <div className="flex flex-wrap items-center gap-4 mt-2 text-xs text-slate-400">
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-emerald-500 inline-block" /> Goal
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-sky-400 inline-block" /> Saved
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-slate-500 inline-block" /> Off Target / Blocked
            </span>
          </div>
        </div>

        {/* Shot Telemetry Inspector */}
        <div className="rounded-lg border border-slate-800 bg-slate-950/70 p-4 space-y-3">
          <div className="text-xs font-mono uppercase tracking-wider text-slate-400">
            Shot Telemetry Inspector
          </div>
          {hovered ? (
            <div className="space-y-2 text-sm">
              <div className="font-semibold text-slate-100">
                {hovered.player_name ?? "Unknown Player"}
              </div>
              <div className="text-xs text-sky-400">
                {hovered.team_name} · {hovered.minute}&apos;
              </div>
              <div className="grid grid-cols-2 gap-2 pt-2 border-t border-slate-800 font-mono text-xs">
                <div>
                  <div className="text-slate-500">xG Value</div>
                  <div className="text-slate-100 font-semibold">
                    {(hovered.xg ?? 0).toFixed(3)}
                  </div>
                </div>
                <div>
                  <div className="text-slate-500">Outcome</div>
                  <div
                    className={`font-semibold ${
                      hovered.outcome === "Goal"
                        ? "text-emerald-400"
                        : "text-slate-200"
                    }`}
                  >
                    {hovered.outcome ?? "Unknown"}
                  </div>
                </div>
                <div>
                  <div className="text-slate-500">Pitch X / Y</div>
                  <div className="text-slate-300">
                    {hovered.location_x.toFixed(1)}, {hovered.location_y.toFixed(1)}
                  </div>
                </div>
                <div>
                  <div className="text-slate-500">Target End</div>
                  <div className="text-slate-300">
                    {hovered.end_x ? `${hovered.end_x.toFixed(1)}, ${hovered.end_y?.toFixed(1)}` : "—"}
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <p className="text-xs text-slate-400 leading-relaxed">
              Hover over any shot marker on the 120x80 pitch to inspect exact StatsBomb xG, outcome, and spatial coordinates.
            </p>
          )}
        </div>
      </div>
    </div>
  );
}

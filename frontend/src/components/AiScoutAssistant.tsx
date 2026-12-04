"use client";

import React, { useState } from "react";
import { Bot, Send, Sparkles } from "lucide-react";

interface CandidatePlayer {
  player_id: number;
  player_name: string;
  primary_position: string | null;
  team_name: string;
  matches_played: number;
  shots: number;
  goals: number;
  total_xg: number;
  pass_accuracy_pct: number;
  final_third_entries: number;
  xg_percentile: number;
  progression_percentile: number;
}

interface AssistantResult {
  prompt: string;
  parsed_criteria: {
    min_passes: number;
    min_xg: number;
    min_pass_acc: number;
    min_final_third: number;
    search_term: string | null;
    sort_by: string;
  };
  candidates: CandidatePlayer[];
  tactical_verdict: string;
  source: string;
}

const PRESET_BRIEFS = [
  "Find midfielders with 80% pass accuracy and strong final-third progression",
  "Clinical forwards with at least 0.4 xG and high goal output",
  "Spain players with strong ball retention and progression",
  "High-volume progressors with 10+ final-third entries",
];

export function AiScoutAssistant({ apiBase }: { apiBase: string }) {
  const [prompt, setPrompt] = useState(PRESET_BRIEFS[0]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<AssistantResult | null>(null);

  async function runQuery(text: string) {
    if (!text.trim()) return;
    setLoading(true);
    setError(null);
    try {
      const res = await fetch(`${apiBase}/api/v1/scouting/assistant/query`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ prompt: text }),
      });
      if (!res.ok) {
        throw new Error(await res.text());
      }
      const data: AssistantResult = await res.json();
      setResult(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to run scouting query");
    } finally {
      setLoading(false);
    }
  }

  return (
    <section className="space-y-5">
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base font-semibold text-slate-100 flex items-center gap-2">
              <Bot className="w-5 h-5 text-sky-400" />
              AI Recruitment Scout Assistant
            </h2>
            <p className="text-xs text-slate-400">
              Translates tactical scouting briefs into parameterized PostgreSQL queries and evidence-grounded verdicts
            </p>
          </div>
          {result && (
            <span className="text-[11px] font-mono px-2.5 py-1 rounded bg-sky-500/10 text-sky-300 border border-sky-500/30">
              Engine: {result.source}
            </span>
          )}
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            runQuery(prompt);
          }}
          className="flex flex-col sm:flex-row gap-2.5"
        >
          <input
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder="Describe the player profile you are scouting..."
            className="flex-1 px-3.5 py-2.5 rounded-lg bg-slate-950 border border-slate-800 text-sm text-slate-100 focus:outline-none focus:border-sky-500"
          />
          <button
            type="submit"
            disabled={loading}
            className="px-4 py-2.5 rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-50 text-slate-950 font-semibold text-sm flex items-center justify-center gap-2 transition"
          >
            <Send className="w-4 h-4" />
            {loading ? "Scouting..." : "Run Scout Query"}
          </button>
        </form>

        <div className="flex flex-wrap gap-2">
          {PRESET_BRIEFS.map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => {
                setPrompt(preset);
                runQuery(preset);
              }}
              className="text-xs px-3 py-1.5 rounded-md bg-slate-950 border border-slate-800 text-slate-300 hover:border-sky-500/60 hover:text-sky-300 transition"
            >
              {preset}
            </button>
          ))}
        </div>
      </div>

      {error && (
        <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-300">
          {error}
        </div>
      )}

      {result && (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
            <div className="flex items-center gap-2 text-xs font-mono text-amber-300 uppercase">
              <Sparkles className="w-4 h-4" />
              Tactical Scout Verdict
            </div>
            <p className="text-sm text-slate-200 leading-relaxed">
              {result.tactical_verdict}
            </p>
            <div className="pt-3 border-t border-slate-800 space-y-1.5 text-xs font-mono text-slate-400">
              <div className="text-slate-300 font-semibold">SQL Filters Executed:</div>
              <div>sort_by: {result.parsed_criteria.sort_by}</div>
              <div>min_pass_acc: {result.parsed_criteria.min_pass_acc}%</div>
              <div>min_xg: {result.parsed_criteria.min_xg}</div>
              <div>min_final_third: {result.parsed_criteria.min_final_third}</div>
              <div>search_term: {result.parsed_criteria.search_term ?? "any"}</div>
            </div>
          </div>

          <div className="lg:col-span-2 rounded-xl border border-slate-800 bg-slate-900/60 overflow-hidden">
            <div className="px-4 py-3 border-b border-slate-800 text-xs font-mono uppercase text-slate-400">
              Matched PostgreSQL Candidates ({result.candidates.length})
            </div>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="bg-slate-950/60 text-slate-400 font-mono uppercase">
                  <tr>
                    <th className="px-4 py-3">Player</th>
                    <th className="px-3 py-3">Team</th>
                    <th className="px-3 py-3 text-right">G / Sh</th>
                    <th className="px-3 py-3 text-right">xG (%ile)</th>
                    <th className="px-3 py-3 text-right">Pass %</th>
                    <th className="px-4 py-3 text-right">Final 3rd</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/70">
                  {result.candidates.map((c) => (
                    <tr key={c.player_id} className="hover:bg-slate-800/40">
                      <td className="px-4 py-3 font-medium text-slate-100">
                        <div>{c.player_name}</div>
                        <div className="text-[11px] text-slate-500">
                          {c.primary_position ?? "Outfield"}
                        </div>
                      </td>
                      <td className="px-3 py-3 text-slate-300">{c.team_name}</td>
                      <td className="px-3 py-3 text-right font-mono text-slate-200">
                        {c.goals} / {c.shots}
                      </td>
                      <td className="px-3 py-3 text-right font-mono text-emerald-400">
                        {c.total_xg.toFixed(2)} ({c.xg_percentile}%)
                      </td>
                      <td className="px-3 py-3 text-right font-mono text-sky-300">
                        {c.pass_accuracy_pct.toFixed(1)}%
                      </td>
                      <td className="px-4 py-3 text-right font-mono text-slate-200">
                        {c.final_third_entries} ({c.progression_percentile}%)
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

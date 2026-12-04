use crate::scouting::{
    self, PlayerSpatialProfile, ScoutFilter, ScoutedPlayerMetrics, SimilarPlayerMatch,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::sync::OnceLock;
use std::time::Duration;

fn ai_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(8))
            .build()
            .expect("failed to build Gemini HTTP client")
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutReportNarrative {
    pub tactical_archetype: String,
    pub executive_summary: String,
    pub strengths: Vec<String>,
    pub development_areas: Vec<String>,
    pub ideal_system_fit: String,
    pub recruitment_verdict: String,
}

#[derive(Debug, Serialize)]
pub struct PlayerAiDossierResponse {
    pub player: ScoutedPlayerMetrics,
    pub spatial: PlayerSpatialProfile,
    pub similar_players: Vec<SimilarPlayerMatch>,
    pub report: ScoutReportNarrative,
    pub source: String,
}

#[derive(Debug, Serialize)]
pub struct AssistantQueryResponse {
    pub prompt: String,
    pub parsed_criteria: ScoutFilter,
    pub candidates: Vec<ScoutedPlayerMetrics>,
    pub tactical_verdict: String,
    pub source: String,
}

#[derive(Debug, Deserialize)]
struct GeminiResponse {
    candidates: Option<Vec<GeminiCandidate>>,
}

#[derive(Debug, Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiContent>,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    parts: Option<Vec<GeminiPart>>,
}

#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

async fn call_gemini_json<T: serde::de::DeserializeOwned>(prompt: &str) -> anyhow::Result<T> {
    let api_key = std::env::var("GEMINI_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("GEMINI_API_KEY not configured"))?;

    let model = std::env::var("GEMINI_MODEL")
        .ok()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "gemini-3-flash-preview".to_string());

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );

    let body = serde_json::json!({
        "contents": [{ "parts": [{ "text": prompt }] }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json"
        }
    });

    let resp = ai_http_client()
        .post(&url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json::<GeminiResponse>()
        .await?;

    let raw_text = resp
        .candidates
        .and_then(|c| c.into_iter().next())
        .and_then(|c| c.content)
        .and_then(|c| c.parts)
        .and_then(|p| p.into_iter().next())
        .and_then(|p| p.text)
        .ok_or_else(|| anyhow::anyhow!("Empty Gemini response payload"))?;

    let parsed = serde_json::from_str::<T>(&raw_text)?;
    Ok(parsed)
}

/// Deterministic, telemetry-grounded fallback scout report (zero external API dependency).
pub fn build_deterministic_dossier(
    player: &ScoutedPlayerMetrics,
    spatial: &PlayerSpatialProfile,
    similar: &[SimilarPlayerMatch],
) -> ScoutReportNarrative {
    let archetype = if player.xg_percentile >= 80.0 && player.progression_percentile >= 70.0 {
        "High-Threat Ball Progressor & Finisher"
    } else if player.xg_percentile >= 75.0 {
        "Penalty-Box Goal Threat"
    } else if player.progression_percentile >= 75.0 && player.pass_acc_percentile >= 65.0 {
        "Progressive Playmaker & Zone-14 Connector"
    } else if player.pass_acc_percentile >= 80.0 {
        "High-Retention Tempo Controller"
    } else {
        "Balanced Rotational Contributor"
    }
    .to_string();

    let xg_diff = player.goals as f64 - player.total_xg;
    let finishing_note = if xg_diff >= 0.3 {
        format!(
            "Outperformed expected goals by +{xg_diff:.2} ({}G from {:.2} xG), indicating clinical finishing.",
            player.goals, player.total_xg
        )
    } else if xg_diff <= -0.3 {
        format!(
            "Underperformed expected goals by {xg_diff:.2} ({}G from {:.2} xG); generating high-value shots with finishing regression upside.",
            player.goals, player.total_xg
        )
    } else {
        format!(
            "Converting inline with expected shot quality ({}G from {:.2} xG).",
            player.goals, player.total_xg
        )
    };

    let mut strengths = Vec::new();
    if player.xg_percentile >= 70.0 {
        strengths.push(format!(
            "Ranks at the {}th percentile in cumulative xG ({:.2} across {} match(es), {} inside-box shots).",
            player.xg_percentile, player.total_xg, player.matches_played, spatial.box_shots
        ));
    }
    if player.progression_percentile >= 65.0 || spatial.progressive_passes >= 4 {
        strengths.push(format!(
            "Strong territorial progression: {} final-third entries ({}th percentile) with {} progressive passes and {} progressive carries.",
            player.final_third_entries, player.progression_percentile, spatial.progressive_passes, spatial.progressive_carries
        ));
    }
    if player.pass_accuracy_pct >= 80.0 {
        strengths.push(format!(
            "Reliable ball retention at {:.1}% completion ({}/{} passes).",
            player.pass_accuracy_pct, player.passes_completed, player.passes_attempted
        ));
    }
    if strengths.is_empty() {
        strengths.push(format!(
            "Consistent two-way involvement: {} passes attempted at {:.1}% accuracy with {} final-third entries.",
            player.passes_attempted, player.pass_accuracy_pct, player.final_third_entries
        ));
    }

    let mut development_areas = Vec::new();
    if player.pass_acc_percentile < 45.0 {
        development_areas.push(format!(
            "Pass security sits in the {}th cohort percentile ({:.1}%); higher-risk vertical distribution increases turnover exposure.",
            player.pass_acc_percentile, player.pass_accuracy_pct
        ));
    }
    if spatial.outside_box_shots > spatial.box_shots && player.shots > 0 {
        development_areas.push(format!(
            "Shot selection leans speculative ({} outside-box vs {} inside-box, avg distance {:.1}m).",
            spatial.outside_box_shots, spatial.box_shots, spatial.avg_shot_distance
        ));
    }
    if development_areas.is_empty() {
        development_areas.push(format!(
            "Sample size spans {} ingested match(es); expand multi-match tracking minutes before final valuation.",
            player.matches_played
        ));
    }

    let comp_names: Vec<&str> = similar.iter().take(2).map(|s| s.player_name.as_str()).collect();
    let comp_clause = if comp_names.is_empty() {
        "the top cohort benchmarks".to_string()
    } else {
        comp_names.join(" and ")
    };

    let ideal_system_fit = if player.progression_percentile >= 70.0 {
        "Possession-dominant 4-3-3 or 4-2-3-1 exploiting half-space progression and fast combinations into Zone 14."
    } else if player.xg_percentile >= 75.0 {
        "Vertical transition or cutback-oriented front three maximizing penalty-box touches."
    } else {
        "Structured double-pivot or compact mid-block emphasizing safe circulation."
    }
    .to_string();

    ScoutReportNarrative {
        tactical_archetype: archetype,
        executive_summary: format!(
            "{} ({}) operates primarily as a {} and profiles closest statistically to {}. {}",
            player.player_name,
            player.team_name,
            player.primary_position.as_deref().unwrap_or("Outfield Player"),
            comp_clause,
            finishing_note
        ),
        strengths,
        development_areas,
        ideal_system_fit,
        recruitment_verdict: if player.xg_percentile >= 85.0 || player.progression_percentile >= 85.0 {
            "Priority Shortlist — Elite tournament output across primary KPIs.".to_string()
        } else {
            "Monitor & Expand Sample — Solid underlying indicators across observed matches.".to_string()
        },
    }
}

/// Generate a grounded AI Tactical Scout Report for a player in PostgreSQL.
pub async fn generate_player_dossier(
    pool: &PgPool,
    player_id: i32,
) -> anyhow::Result<Option<PlayerAiDossierResponse>> {
    let Some(player) = scouting::get_player_metrics(pool, player_id).await? else {
        return Ok(None);
    };
    let spatial = scouting::get_player_spatial_profile(pool, player_id).await?;
    let similar = scouting::get_similar_players(pool, player_id, 3).await?;

    let prompt = format!(
        r#"You are an elite UEFA-licensed Football Recruitment & Data Analyst.
Generate a concise, evidence-grounded scouting dossier strictly from the verified PostgreSQL telemetry below. Do NOT invent any unprovided matches, clubs, or statistics.

Player Telemetry:
{}

Spatial Profile (StatsBomb 120x80 coordinates):
{}

Closest Statistical Matches (SQL Z-score):
{}

Return ONLY valid JSON matching this exact schema:
{{
  "tactical_archetype": "short 3-6 word tactical role label",
  "executive_summary": "2 concise analytical sentences citing exact numbers",
  "strengths": ["2-3 bullet points citing exact numbers"],
  "development_areas": ["1-2 concise watchouts citing exact numbers"],
  "ideal_system_fit": "1 sentence tactical system fit",
  "recruitment_verdict": "Shortlist verdict in 1 sentence"
}}"#,
        serde_json::to_string_pretty(&player)?,
        serde_json::to_string_pretty(&spatial)?,
        serde_json::to_string_pretty(&similar)?
    );

    let (report, source) = match call_gemini_json::<ScoutReportNarrative>(&prompt).await {
        Ok(ai_report) => (
            ai_report,
            std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-3-flash-preview".to_string()),
        ),
        Err(err) => {
            tracing::info!("Using deterministic SQL tactical scout engine ({err})");
            (
                build_deterministic_dossier(&player, &spatial, &similar),
                "sql_deterministic_scout".to_string(),
            )
        }
    };

    Ok(Some(PlayerAiDossierResponse {
        player,
        spatial,
        similar_players: similar,
        report,
        source,
    }))
}

/// Deterministic natural-language brief -> safe parameterized SQL filter parser.
pub fn parse_brief_heuristic(brief: &str) -> ScoutFilter {
    let lower = brief.to_lowercase();
    let mut filter = ScoutFilter::default();

    // Extract percentage thresholds like "80%" or "> 85% pass"
    for token in lower.split(|c: char| !c.is_ascii_digit() && c != '.') {
        if let Ok(num) = token.parse::<f64>() {
            if lower.contains("pass") && (50.0..=100.0).contains(&num) {
                filter.min_pass_acc = num;
            } else if lower.contains("xg") && (0.05..=10.0).contains(&num) {
                filter.min_xg = num;
            } else if (lower.contains("final") || lower.contains("progress")) && (1.0..=50.0).contains(&num) {
                filter.min_final_third = num as i64;
            }
        }
    }

    if lower.contains("midfield") {
        filter.search_term = Some("midfield".to_string());
    } else if lower.contains("wing") {
        filter.search_term = Some("wing".to_string());
    } else if lower.contains("forward") || lower.contains("striker") {
        filter.search_term = Some("forward".to_string());
    } else if lower.contains("spain") {
        filter.search_term = Some("spain".to_string());
    } else if lower.contains("england") {
        filter.search_term = Some("england".to_string());
    } else if lower.contains("france") {
        filter.search_term = Some("france".to_string());
    } else if lower.contains("argentina") {
        filter.search_term = Some("argentina".to_string());
    }

    if lower.contains("progress") || lower.contains("final third") || lower.contains("creative") {
        filter.sort_by = "progression".to_string();
    } else if lower.contains("pass accuracy") || lower.contains("retention") || lower.contains("tempo") {
        filter.sort_by = "pass_accuracy".to_string();
    } else if lower.contains("goal") || lower.contains("clinical") || lower.contains("finish") {
        filter.sort_by = "goals".to_string();
    }

    filter.limit = 10;
    filter
}

/// Run natural-language recruitment discovery directly against PostgreSQL.
pub async fn run_assistant_query(
    pool: &PgPool,
    brief: &str,
) -> anyhow::Result<AssistantQueryResponse> {
    let parse_prompt = format!(
        r#"Translate this football scouting recruitment request into strict filter parameters.
Request: "{brief}"

Return ONLY valid JSON:
{{
  "min_passes": 10,
  "min_xg": 0.0,
  "min_pass_acc": 0.0,
  "min_final_third": 0,
  "search_term": null,
  "sort_by": "xg",
  "limit": 10
}}
Rules: sort_by must be one of "xg", "pass_accuracy", "progression", "goals". Keep search_term short (e.g., "Midfield", "Wing", "Forward", "Spain") or null."#
    );

    let (parsed_criteria, mut source) = match call_gemini_json::<ScoutFilter>(&parse_prompt).await {
        Ok(mut f) => {
            f.limit = f.limit.clamp(1, 25);
            (f, std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-3-flash-preview".to_string()))
        }
        Err(_) => (parse_brief_heuristic(brief), "sql_query_planner".to_string()),
    };

    let candidates = scouting::query_scouted_players(pool, &parsed_criteria).await?;

    let tactical_verdict = if candidates.is_empty() {
        "No players matched all combined thresholds in the current PostgreSQL dataset. Try lowering pass accuracy or xG thresholds, or ingesting more matches.".to_string()
    } else {
        let top = &candidates[0];
        if source != "sql_query_planner" {
            let synth_prompt = format!(
                "Summarize these top {} PostgreSQL scouting results for the brief '{}'. Cite only exact numbers from JSON in 2 sentences. Return JSON {{\"verdict\": \"...\"}}.\nData: {}",
                candidates.len(),
                brief,
                serde_json::to_string(&candidates.iter().take(5).collect::<Vec<_>>())?
            );
            #[derive(Deserialize)]
            struct VerdictOut {
                verdict: String,
            }
            match call_gemini_json::<VerdictOut>(&synth_prompt).await {
                Ok(v) => v.verdict,
                Err(_) => {
                    source = "sql_query_planner".to_string();
                    format!(
                        "Found {} matching players in PostgreSQL. Top match is {} ({}) with {:.2} xG ({}th %ile), {:.1}% pass accuracy, and {} final-third entries.",
                        candidates.len(),
                        top.player_name,
                        top.team_name,
                        top.total_xg,
                        top.xg_percentile,
                        top.pass_accuracy_pct,
                        top.final_third_entries
                    )
                }
            }
        } else {
            format!(
                "Matched {} players from PostgreSQL. Lead candidate is {} ({}) with {:.2} xG ({}th %ile), {:.1}% pass accuracy, and {} final-third entries.",
                candidates.len(),
                top.player_name,
                top.team_name,
                top.total_xg,
                top.xg_percentile,
                top.pass_accuracy_pct,
                top.final_third_entries
            )
        }
    };

    Ok(AssistantQueryResponse {
        prompt: brief.to_string(),
        parsed_criteria,
        candidates,
        tactical_verdict,
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_brief_heuristic() {
        let filter = parse_brief_heuristic(
            "Find creative midfielders with >80% pass accuracy and strong progression",
        );
        assert_eq!(filter.min_pass_acc, 80.0);
        assert_eq!(filter.search_term.as_deref(), Some("midfield"));
        assert_eq!(filter.sort_by, "progression");
    }

    #[test]
    fn test_deterministic_dossier_generation() {
        let player = ScoutedPlayerMetrics {
            player_id: 5503,
            player_name: "Lionel Messi".to_string(),
            primary_position: Some("Right Wing".to_string()),
            team_name: "Argentina".to_string(),
            matches_played: 1,
            shots: 5,
            goals: 2,
            total_xg: 1.455,
            passes_attempted: 60,
            passes_completed: 49,
            pass_accuracy_pct: 81.7,
            final_third_entries: 14,
            xg_percentile: 99.3,
            pass_acc_percentile: 65.0,
            progression_percentile: 91.4,
        };
        let spatial = PlayerSpatialProfile {
            box_shots: 4,
            outside_box_shots: 1,
            avg_shot_distance: 13.4,
            progressive_passes: 7,
            progressive_carries: 5,
        };
        let dossier = build_deterministic_dossier(&player, &spatial, &[]);
        assert_eq!(dossier.tactical_archetype, "High-Threat Ball Progressor & Finisher");
        assert!(dossier.executive_summary.contains("Lionel Messi"));
        assert!(!dossier.strengths.is_empty());
    }
}

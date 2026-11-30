use crate::models::{PlayerMatchSummary, StatsBombEvent};
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

const STATSBOMB_CDN_BASE: &str =
    "https://cdn.jsdelivr.net/gh/hudl/open-data@master/data";
const STATSBOMB_RAW_BASE: &str =
    "https://raw.githubusercontent.com/hudl/open-data/master/data";

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build reqwest client")
    })
}

async fn fetch_json_with_fallback<T: serde::de::DeserializeOwned>(
    relative_path: &str,
) -> anyhow::Result<T> {
    let cdn_url = format!("{STATSBOMB_CDN_BASE}/{relative_path}");
    match http_client().get(&cdn_url).send().await {
        Ok(resp) if resp.status().is_success() => return Ok(resp.json::<T>().await?),
        Ok(resp) => tracing::warn!("CDN returned {} for {}, falling back to raw", resp.status(), relative_path),
        Err(err) => tracing::warn!("CDN fetch error ({err}) for {}, falling back to raw", relative_path),
    }

    let raw_url = format!("{STATSBOMB_RAW_BASE}/{relative_path}");
    let data = http_client()
        .get(&raw_url)
        .send()
        .await?
        .error_for_status()?
        .json::<T>()
        .await?;
    Ok(data)
}

#[derive(Debug, Deserialize)]
pub struct StatsBombMatchMeta {
    pub match_id: i32,
    pub match_date: Option<String>,
    pub home_score: Option<i32>,
    pub away_score: Option<i32>,
    pub competition: SbCompRef,
    pub season: SbSeasonRef,
    pub home_team: SbTeamRef,
    pub away_team: SbTeamRef,
    pub stadium: Option<SbNamedRef>,
}

#[derive(Debug, Deserialize)]
pub struct SbCompRef {
    pub competition_id: i32,
    pub competition_name: String,
    pub country_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SbSeasonRef {
    pub season_id: i32,
    pub season_name: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct SbTeamRef {
    pub home_team_id: Option<i32>,
    pub away_team_id: Option<i32>,
    pub home_team_name: Option<String>,
    pub away_team_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SbNamedRef {
    pub name: String,
}

/// Fetch all match metadata records for a StatsBomb competition + season.
pub async fn fetch_competition_matches(
    comp_id: i32,
    season_id: i32,
) -> anyhow::Result<Vec<StatsBombMatchMeta>> {
    fetch_json_with_fallback(&format!("matches/{comp_id}/{season_id}.json")).await
}

/// Fetch and deserialize all StatsBomb events for a given match ID.
pub async fn fetch_statsbomb_events(match_id: i32) -> anyhow::Result<Vec<StatsBombEvent>> {
    fetch_json_with_fallback(&format!("events/{match_id}.json")).await
}

/// Aggregate per-player shooting and passing metrics from raw StatsBomb events.
pub fn summarize_players(events: &[StatsBombEvent]) -> Vec<PlayerMatchSummary> {
    struct Acc {
        name: String,
        team: String,
        shots: u32,
        goals: u32,
        total_xg: f64,
        passes_attempted: u32,
        passes_completed: u32,
    }

    let mut map: HashMap<i32, Acc> = HashMap::new();

    for ev in events {
        // Exclude penalty shootout (period 5) for open-play/in-match xG accuracy
        if ev.period > 4 {
            continue;
        }
        let Some(player) = &ev.player else {
            continue;
        };

        let entry = map.entry(player.id).or_insert_with(|| Acc {
            name: player.name.clone(),
            team: ev.team.name.clone(),
            shots: 0,
            goals: 0,
            total_xg: 0.0,
            passes_attempted: 0,
            passes_completed: 0,
        });

        match ev.event_type.name.as_str() {
            "Shot" => {
                entry.shots += 1;
                if let Some(shot) = &ev.shot {
                    entry.total_xg += shot.statsbomb_xg.unwrap_or(0.0);
                    if shot.outcome.as_ref().is_some_and(|o| o.name == "Goal") {
                        entry.goals += 1;
                    }
                }
            }
            "Pass" => {
                entry.passes_attempted += 1;
                // In StatsBomb, a Pass with outcome == None was completed
                let completed = ev.pass.as_ref().is_some_and(|p| p.outcome.is_none());
                if completed {
                    entry.passes_completed += 1;
                }
            }
            _ => {}
        }
    }

    let mut summaries: Vec<PlayerMatchSummary> = map
        .into_iter()
        .map(|(player_id, a)| {
            let pass_accuracy_pct = if a.passes_attempted > 0 {
                ((a.passes_completed as f64 / a.passes_attempted as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            PlayerMatchSummary {
                player_id,
                player_name: a.name,
                team_name: a.team,
                shots: a.shots,
                goals: a.goals,
                total_xg: (a.total_xg * 1000.0).round() / 1000.0,
                passes_attempted: a.passes_attempted,
                passes_completed: a.passes_completed,
                pass_accuracy_pct,
            }
        })
        .collect();

    summaries.sort_by(|a, b| {
        b.total_xg
            .partial_cmp(&a.total_xg)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.passes_completed.cmp(&a.passes_completed))
    });

    summaries
}

/// Idempotently persist teams, players, match parent metadata, and match events into PostgreSQL.
pub async fn persist_events_to_db(
    pool: &PgPool,
    match_id: i32,
    events: &[StatsBombEvent],
    meta: Option<&StatsBombMatchMeta>,
) -> anyhow::Result<usize> {
    let mut tx = pool.begin().await?;

    // Collect unique teams and players first
    let mut teams: HashMap<i32, &str> = HashMap::new();
    let mut players: HashMap<i32, (&str, Option<&str>)> = HashMap::new();

    for ev in events {
        teams.entry(ev.team.id).or_insert(&ev.team.name);
        if let Some(p) = &ev.player {
            let pos = ev.position.as_ref().map(|pos| pos.name.as_str());
            players.entry(p.id).or_insert((&p.name, pos));
        }
    }

    let team_ids_vec: Vec<i32> = teams.keys().copied().collect();
    let team_names_vec: Vec<&str> = teams.values().copied().collect();
    sqlx::query(
        "INSERT INTO teams (id, name) SELECT * FROM UNNEST($1::int4[], $2::text[]) ON CONFLICT (id) DO NOTHING",
    )
    .bind(&team_ids_vec)
    .bind(&team_names_vec)
    .execute(&mut *tx)
    .await?;

    // Ensure competition and match parent rows exist to satisfy foreign keys
    let (comp_id, season_id, comp_name, season_name, country_name) = if let Some(m) = meta {
        (
            m.competition.competition_id,
            m.season.season_id,
            m.competition.competition_name.as_str(),
            m.season.season_name.as_str(),
            m.competition.country_name.as_deref(),
        )
    } else {
        (0, 0, "StatsBomb Open Match", "Unknown", None)
    };

    let comp_pk: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO competitions (competition_id, season_id, competition_name, season_name, country_name)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (competition_id, season_id) DO UPDATE
            SET competition_name = EXCLUDED.competition_name
        RETURNING id
        "#,
    )
    .bind(comp_id)
    .bind(season_id)
    .bind(comp_name)
    .bind(season_name)
    .bind(country_name)
    .fetch_one(&mut *tx)
    .await?;

    let mut team_ids: Vec<i32> = teams.keys().copied().collect();
    team_ids.sort_unstable();
    let fallback_home = team_ids.first().copied().unwrap_or(0);
    let fallback_away = team_ids.get(1).copied().unwrap_or(fallback_home);

    let (home_id, away_id, home_score, away_score, match_date_str, stadium) = if let Some(m) = meta {
        (
            m.home_team.home_team_id.unwrap_or(fallback_home),
            m.away_team.away_team_id.unwrap_or(fallback_away),
            m.home_score.unwrap_or(0),
            m.away_score.unwrap_or(0),
            m.match_date.as_deref(),
            m.stadium.as_ref().map(|s| s.name.as_str()),
        )
    } else {
        (fallback_home, fallback_away, 0, 0, None, None)
    };

    let parsed_date = match_date_str.and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

    sqlx::query(
        r#"
        INSERT INTO matches (id, competition_pk, match_date, home_team_id, away_team_id, home_score, away_score, stadium)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(match_id)
    .bind(comp_pk)
    .bind(parsed_date)
    .bind(home_id)
    .bind(away_id)
    .bind(home_score)
    .bind(away_score)
    .bind(stadium)
    .execute(&mut *tx)
    .await?;

    let mut player_ids_vec: Vec<i32> = Vec::with_capacity(players.len());
    let mut player_names_vec: Vec<&str> = Vec::with_capacity(players.len());
    let mut player_pos_vec: Vec<Option<&str>> = Vec::with_capacity(players.len());
    for (id, (name, pos)) in &players {
        player_ids_vec.push(*id);
        player_names_vec.push(*name);
        player_pos_vec.push(*pos);
    }
    sqlx::query(
        "INSERT INTO players (id, name, primary_position) SELECT * FROM UNNEST($1::int4[], $2::text[], $3::text[]) ON CONFLICT (id) DO NOTHING",
    )
    .bind(&player_ids_vec)
    .bind(&player_names_vec)
    .bind(&player_pos_vec)
    .execute(&mut *tx)
    .await?;

    let n = events.len();
    let mut ev_ids = Vec::with_capacity(n);
    let mut ev_match_ids = Vec::with_capacity(n);
    let mut ev_indexes = Vec::with_capacity(n);
    let mut ev_periods = Vec::with_capacity(n);
    let mut ev_minutes = Vec::with_capacity(n);
    let mut ev_seconds = Vec::with_capacity(n);
    let mut ev_possessions = Vec::with_capacity(n);
    let mut ev_team_ids = Vec::with_capacity(n);
    let mut ev_player_ids = Vec::with_capacity(n);
    let mut ev_types = Vec::with_capacity(n);
    let mut ev_outcomes: Vec<Option<&str>> = Vec::with_capacity(n);
    let mut ev_loc_x = Vec::with_capacity(n);
    let mut ev_loc_y = Vec::with_capacity(n);
    let mut ev_end_x = Vec::with_capacity(n);
    let mut ev_end_y = Vec::with_capacity(n);
    let mut ev_xgs = Vec::with_capacity(n);
    let mut ev_extras: Vec<Option<serde_json::Value>> = Vec::with_capacity(n);

    for ev in events {
        let loc_x = ev.location.as_ref().and_then(|l| l.first().copied());
        let loc_y = ev.location.as_ref().and_then(|l| l.get(1).copied());
        let (end_x, end_y, xg, outcome, extra_val) = if let Some(shot) = &ev.shot {
            (
                shot.end_location.as_ref().and_then(|l| l.first().copied()),
                shot.end_location.as_ref().and_then(|l| l.get(1).copied()),
                shot.statsbomb_xg,
                shot.outcome.as_ref().map(|o| o.name.as_str()),
                serde_json::to_value(shot).ok(),
            )
        } else if let Some(pass) = &ev.pass {
            (
                pass.end_location.as_ref().and_then(|l| l.first().copied()),
                pass.end_location.as_ref().and_then(|l| l.get(1).copied()),
                None,
                pass.outcome.as_ref().map(|o| o.name.as_str()),
                serde_json::to_value(pass).ok(),
            )
        } else if let Some(carry) = &ev.carry {
            (
                carry.end_location.as_ref().and_then(|l| l.first().copied()),
                carry.end_location.as_ref().and_then(|l| l.get(1).copied()),
                None,
                None,
                None,
            )
        } else {
            (None, None, None, None, None)
        };

        ev_ids.push(ev.id);
        ev_match_ids.push(match_id);
        ev_indexes.push(ev.index);
        ev_periods.push(ev.period);
        ev_minutes.push(ev.minute);
        ev_seconds.push(ev.second);
        ev_possessions.push(ev.possession);
        ev_team_ids.push(ev.team.id);
        ev_player_ids.push(ev.player.as_ref().map(|p| p.id));
        ev_types.push(ev.event_type.name.as_str());
        ev_outcomes.push(outcome);
        ev_loc_x.push(loc_x);
        ev_loc_y.push(loc_y);
        ev_end_x.push(end_x);
        ev_end_y.push(end_y);
        ev_xgs.push(xg);
        ev_extras.push(extra_val);
    }

    let res = sqlx::query(
        r#"
        INSERT INTO match_events (
            id, match_id, event_index, period, minute, second, possession,
            team_id, player_id, event_type, outcome,
            location_x, location_y, end_x, end_y, xg, extra_data
        )
        SELECT * FROM UNNEST(
            $1::uuid[], $2::int4[], $3::int4[], $4::int4[], $5::int4[], $6::int4[], $7::int4[],
            $8::int4[], $9::int4[], $10::text[], $11::text[],
            $12::float8[], $13::float8[], $14::float8[], $15::float8[], $16::float8[], $17::jsonb[]
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(&ev_ids)
    .bind(&ev_match_ids)
    .bind(&ev_indexes)
    .bind(&ev_periods)
    .bind(&ev_minutes)
    .bind(&ev_seconds)
    .bind(&ev_possessions)
    .bind(&ev_team_ids)
    .bind(&ev_player_ids)
    .bind(&ev_types)
    .bind(&ev_outcomes)
    .bind(&ev_loc_x)
    .bind(&ev_loc_y)
    .bind(&ev_end_x)
    .bind(&ev_end_y)
    .bind(&ev_xgs)
    .bind(&ev_extras)
    .execute(&mut *tx)
    .await?;

    let inserted = res.rows_affected() as usize;
    tx.commit().await?;
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_summarize_players_xg_and_pass_accuracy() {
        let raw_json = r#"[
            {
                "id": "11111111-1111-1111-1111-111111111111",
                "index": 1, "period": 1, "minute": 10, "second": 5, "possession": 3,
                "type": {"id": 16, "name": "Shot"},
                "team": {"id": 779, "name": "Argentina"},
                "player": {"id": 5503, "name": "Lionel Andrés Messi Cuccittini"},
                "location": [108.0, 40.0],
                "shot": {"statsbomb_xg": 0.7835, "outcome": {"id": 97, "name": "Goal"}}
            },
            {
                "id": "22222222-2222-2222-2222-222222222222",
                "index": 2, "period": 1, "minute": 12, "second": 10, "possession": 4,
                "type": {"id": 30, "name": "Pass"},
                "team": {"id": 779, "name": "Argentina"},
                "player": {"id": 5503, "name": "Lionel Andrés Messi Cuccittini"},
                "location": [75.0, 42.0],
                "pass": {"end_location": [95.0, 30.0]}
            },
            {
                "id": "33333333-3333-3333-3333-333333333333",
                "index": 3, "period": 1, "minute": 14, "second": 20, "possession": 5,
                "type": {"id": 30, "name": "Pass"},
                "team": {"id": 779, "name": "Argentina"},
                "player": {"id": 5503, "name": "Lionel Andrés Messi Cuccittini"},
                "location": [80.0, 35.0],
                "pass": {"end_location": [102.0, 20.0], "outcome": {"id": 9, "name": "Incomplete"}}
            }
        ]"#;

        let events: Vec<StatsBombEvent> = serde_json::from_str(raw_json).unwrap();
        let summary = summarize_players(&events);

        assert_eq!(summary.len(), 1);
        let messi = &summary[0];
        assert_eq!(messi.shots, 1);
        assert_eq!(messi.goals, 1);
        assert!((messi.total_xg - 0.784).abs() < 0.001);
        assert_eq!(messi.passes_attempted, 2);
        assert_eq!(messi.passes_completed, 1);
        assert_eq!(messi.pass_accuracy_pct, 50.0);
    }
}

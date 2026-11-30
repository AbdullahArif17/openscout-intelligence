-- Milestone 3: Persist live 2026 match telemetry snapshots in PostgreSQL

CREATE TABLE IF NOT EXISTS live_matches (
    id SERIAL PRIMARY KEY,
    league VARCHAR(64) NOT NULL,
    event_id VARCHAR(64) NOT NULL,
    match_date VARCHAR(64) NOT NULL,
    home_team VARCHAR(120) NOT NULL,
    away_team VARCHAR(120) NOT NULL,
    home_score VARCHAR(16) NOT NULL,
    away_score VARCHAR(16) NOT NULL,
    report_payload JSONB NOT NULL,
    fetched_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_live_league_event UNIQUE (league, event_id)
);

CREATE INDEX IF NOT EXISTS ix_live_matches_fetched ON live_matches (fetched_at DESC);

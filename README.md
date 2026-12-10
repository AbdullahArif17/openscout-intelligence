# OpenScout Intelligence

**Live Production App:** https://frontend-topaz-six-52.vercel.app

A full-stack football scouting, spatial pitch analysis, and live 2026 match telemetry platform built with **Rust (`Axum` + `Tokio` + `SQLx`)**, **PostgreSQL 16 (Neon)**, **Next.js 15 (TypeScript + Vercel)**, and a **Python (`mplsoccer` + `statsbombpy`)** visualization sidecar.

![OpenScout Intelligence Dashboard](docs/images/openscout_milestone3_dashboard.png)

![AI Recruitment Scout Assistant](docs/images/openscout_milestone4_ai_scout.png)

![UCL Live Match Breakdown (Nov 24, 2026)](docs/images/ucl_nov2026_rma_psv_analysis.png)

## Architecture

- **Rust Core (`/backend-rust`)**:
  - **Bulk ETL (`UNNEST`)**: Fetches Hudl/StatsBomb Open Data via `cdn.jsdelivr.net` (with `gzip` + raw fallback) and batch-inserts ~4,000 events per match into PostgreSQL in a single SQL transaction (`<750 ms` DB write).
  - **SQL Scouting Engine**: Uses PostgreSQL CTEs, `PERCENT_RANK()` window functions, spatial final-third entry filters (`location_x < 80 AND end_x >= 80`), and Z-score Euclidean distance similarity matching.
  - **AI Tactical Scout (`ai_scout.rs`)**: Translates natural-language recruitment briefs into parameterized SQL queries (`POST /api/v1/scouting/assistant/query`) and synthesizes structured player dossiers (`GET /api/v1/scouting/players/:id/dossier`) via `gemini-3-flash-preview` with deterministic telemetry-grounded fallback.
  - **Live 2026 Match Telemetry**: Real-time connector for current-season UEFA Champions League & Premier League match reports with `JSONB` persistence.
- **Frontend (`/frontend`)**: Next.js 15 App Router, TypeScript, Tailwind CSS v4 — featuring the SQL Scouting Leaderboard, Z-score player similarity inspector, interactive 120x80 SVG Pitch Shot Map, and Live 2026 Match Center.
- **Analytics Sidecar (`/backend`)**: Python `statsbombpy` + `mplsoccer` + `matplotlib` scripts for publication-grade charts.

## Quick Start

1. **Start PostgreSQL 16:**
   ```bash
   docker compose up -d
   ```
2. **Run Rust Core (`http://localhost:8080`):**
   ```bash
   cd backend-rust
   cargo run
   ```
3. **Run Next.js Frontend (`http://localhost:3000`):**
   ```bash
   cd frontend
   npm install && npm run dev
   ```
4. **Ingest Euro 2024 Data:**
   ```bash
   curl -X POST "http://localhost:8080/api/v1/ingest/competition/55/season/282?limit=5"
   ```

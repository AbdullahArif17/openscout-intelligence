# Multi-stage production Dockerfile for OpenScout Rust Core (Axum + SQLx)
FROM rust:1.85-slim-bookworm AS builder

WORKDIR /app
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

# Cache dependencies first
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Build actual application
COPY migrations ./migrations
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/openscout-core /usr/local/bin/openscout-core
COPY --from=builder /app/migrations ./migrations

ENV RUST_LOG=openscout_core=info,tower_http=info
ENV PORT=7860
EXPOSE 7860

CMD ["openscout-core"]

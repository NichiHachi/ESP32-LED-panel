# --- Build ---
FROM rust:1-bookworm AS builder

WORKDIR /app

# Copie des manifests puis du code source.
COPY Cargo.toml Cargo.lock ./
COPY src ./src

# Build release.
RUN cargo build --release

# --- Runtime ---
FROM debian:bookworm-slim

RUN apt-get update && \
    apt-get install -y --no-install-recommends ffmpeg ca-certificates && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/esp-led-manager /usr/local/bin/esp-led-manager

# Données persistantes (galerie, état).
VOLUME ["/data"]
ENV LED_DATA_DIR=/data

EXPOSE 18080

CMD ["esp-led-manager"]

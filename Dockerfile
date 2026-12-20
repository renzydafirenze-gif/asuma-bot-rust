# Asuma Bot Rust — binary tunggal
FROM rust:1.95-slim AS build
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev cmake perl && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release && strip target/release/asuma-bot-rust && cp target/release/asuma-bot-rust /usr/local/bin/asuma-bot-rust

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates ffmpeg zip yt-dlp fonts-dejavu-core && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /usr/local/bin/asuma-bot-rust /usr/local/bin/asuma-bot-rust
COPY config.example.toml ./config.example.toml
# Gambar header menu (opsional; wildcard agar build tidak gagal bila belum ada)
COPY menu.jpg* ./
# Sesi + database di volume agar awet
VOLUME ["/app/session", "/app/database"]
CMD ["asuma-bot-rust"]

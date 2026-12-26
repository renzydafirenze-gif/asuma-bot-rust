# Asuma Bot Rust — binary tunggal
FROM rust:1.95-slim AS build
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev cmake perl && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release && strip target/release/asuma-bot-rust && cp target/release/asuma-bot-rust /usr/local/bin/asuma-bot-rust

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates ffmpeg zip unzip fonts-dejavu-core tesseract-ocr tesseract-ocr-ind && rm -rf /var/lib/apt/lists/*
# yt-dlp apt Debian terlalu tua (2025.04.30 -> YouTube error
# "The page needs to be reloaded."). Pakai binary standalone resmi
# dari GitHub releases, versi di-pin; naikkan ARG ini untuk update.
ARG YTDLP_VERSION=2026.12.12
ADD https://github.com/yt-dlp/yt-dlp/releases/download/${YTDLP_VERSION}/yt-dlp_linux /usr/local/bin/yt-dlp
RUN chmod 755 /usr/local/bin/yt-dlp && yt-dlp --version
# yt-dlp >= 2025.11 butuh runtime JavaScript eksternal (Deno >= 2.3,
# aktif default) untuk menyelesaikan challenge player YouTube.
# Tanpa ini ekstraksi jatuh ke client terbatas yang gampang kena
# cek bot ("Sign in to confirm you're not a bot").
ARG DENO_VERSION=v2.7.0
ADD https://github.com/denoland/deno/releases/download/${DENO_VERSION}/deno-x86_64-unknown-linux-gnu.zip /tmp/deno.zip
RUN unzip -o /tmp/deno.zip -d /usr/local/bin && chmod 755 /usr/local/bin/deno \
    && rm /tmp/deno.zip && deno --version
WORKDIR /app
COPY --from=build /usr/local/bin/asuma-bot-rust /usr/local/bin/asuma-bot-rust
COPY config.example.toml ./config.example.toml
# Gambar header menu (opsional; wildcard agar build tidak gagal bila belum ada)
COPY menu.jpg* ./
# Sesi + database di volume agar awet
VOLUME ["/app/session", "/app/database"]
CMD ["asuma-bot-rust"]

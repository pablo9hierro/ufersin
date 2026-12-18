# Build local dos dois backends Rust. Contexto = pasta do backend; BIN = nome do binário.
# Cache de registry/target via BuildKit: rebuild só recompila o que mudou.
# syntax=docker/dockerfile:1.7
FROM rust:1.88-bookworm AS builder
ARG BIN
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY migrations ./migrations
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target,id=target-${BIN} \
    touch src/main.rs && cargo build --release --locked && cp target/release/${BIN} /app/server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 curl && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/server /usr/local/bin/server
ENV PORT=8080
EXPOSE 8080
CMD ["/usr/local/bin/server"]

# Imagem ÚNICA para hospedagem grátis (Render free = 1 serviço, 512 MB).
# Contém os 2 backends Rust + Caddy como roteador interno:
#   /u/*  -> backend  (API Servitrine/ufersin)   porta interna 8081
#   /e/*  -> ecommerce/backend (motor lojas)    porta interna 8082
# Build a partir da RAIZ do repo:  docker build -f deploy/render/Dockerfile .
FROM rust:1.88-bookworm AS build-u
WORKDIR /app
COPY backend/Cargo.toml backend/Cargo.lock backend/rust-toolchain.toml ./
COPY backend/migrations ./migrations
COPY backend/src ./src
RUN cargo build --release

FROM rust:1.88-bookworm AS build-e
WORKDIR /app
COPY ecommerce/backend/Cargo.toml ecommerce/backend/Cargo.lock ecommerce/backend/rust-toolchain.toml ./
COPY ecommerce/backend/migrations ./migrations
COPY ecommerce/backend/src ./src
COPY ecommerce/backend/assets ./assets
RUN cargo build --release

FROM caddy:2-alpine AS caddy

FROM debian:bookworm-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates libssl3 tini \
  && rm -rf /var/lib/apt/lists/*
COPY --from=build-u /app/target/release/ufersin_backend /usr/local/bin/ufersin_backend
COPY --from=build-e /app/target/release/sonset_backend /usr/local/bin/sonset_backend
COPY --from=caddy /usr/bin/caddy /usr/local/bin/caddy
COPY deploy/render/Caddyfile /etc/caddy/Caddyfile
COPY deploy/render/start.sh /usr/local/bin/start.sh
RUN chmod +x /usr/local/bin/start.sh
ENV PDV_PIX_FIX=1
# Render injeta PORT (padrão 10000); o Caddy escuta nela.
EXPOSE 10000
ENTRYPOINT ["/usr/bin/tini","--"]
CMD ["/usr/local/bin/start.sh"]

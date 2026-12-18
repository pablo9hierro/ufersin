#!/bin/sh
# Roda cargo num container (não exige Rust instalado). Uso: local/cargo.sh <pasta-do-backend> <args...>
DIR="$(cd "$1" && pwd -W 2>/dev/null || pwd)"; shift
MSYS_NO_PATHCONV=1 docker run --rm -v "$DIR:/app" -v servitrine-cargo:/usr/local/cargo/registry -v "servitrine-target-$(basename "$(dirname "$DIR")")-check:/target" -e CARGO_TARGET_DIR=/target -w /app rust:1.88-bookworm cargo "$@"

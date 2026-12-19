#!/usr/bin/env bash
# Empacota o frontend do motor (ecommerce/) sob frontend/public/loja
# pra a demo da Servitrine abrir as vitrines mockadas no mesmo domínio
# de produção (…/loja/demo-entrar), sem depender de localhost:5173.
# Também é o painel real do assinante (…/loja/admin/login?tenant=…).
set -eu
# (sem pipefail: alguns ambientes de build do Vercel resolvem `bash` pra um
# shell minimalista que não reconhece a opção; o script não usa pipes onde
# isso importaria, então a proteção não faz falta aqui.)
# Resolvido a partir do caminho do próprio script (não do cwd) pra
# funcionar tanto invocado como `bash scripts/embed-loja-demo.sh` de
# dentro de frontend/ (GitHub Actions) quanto de qualquer outro lugar.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
FRONTEND_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT="$(cd "$FRONTEND_DIR/.." && pwd)"
LOJA_SRC="$ROOT/ecommerce/frontend"
LOJA_OUT="$FRONTEND_DIR/public/loja"

# VITE_API_BASE_URL no projeto Vercel é a API Servitrine (ufersin-api).
# O motor embutido precisa da API do ecommerce — NÃO herdar a errada.
ECOM_API="${VITE_ECOMMERCE_API_URL:-http://localhost:4000}"
RODO_API="${VITE_API_BASE_URL:-http://localhost:4001}"
SB_URL="${VITE_SUPABASE_URL:-https://migkkrwzykpztrakbfij.supabase.co}"
SB_ANON="${VITE_SUPABASE_ANON_KEY:-}"

echo "→ Building ecommerce frontend with base=/loja/ (API=$ECOM_API)"
cd "$LOJA_SRC"
if [ -f package-lock.json ]; then npm ci; else npm install; fi
VITE_BASE_PATH=/loja/ \
  VITE_API_BASE_URL="$ECOM_API" \
  VITE_RODOLETAS_API_URL="$RODO_API" \
  VITE_SUPABASE_URL="$SB_URL" \
  VITE_SUPABASE_ANON_KEY="$SB_ANON" \
  VITE_USE_LOCAL_DB=false \
  VITE_TENANT_SLUG= \
  npm run build

echo "→ Copying dist → frontend/public/loja"
rm -rf "$LOJA_OUT"
mkdir -p "$(dirname "$LOJA_OUT")"
cp -R "$LOJA_SRC/dist" "$LOJA_OUT"
echo "✓ Loja demo pronta em $LOJA_OUT"

# A vitrine pede /brand/* na raiz do domínio (logo e hero da demo), mas o motor
# fica embutido sob /loja/. Publica também na raiz do site.
if [ -d "$LOJA_SRC/public/brand" ]; then
  rm -rf "$FRONTEND_DIR/public/brand"
  cp -R "$LOJA_SRC/public/brand" "$FRONTEND_DIR/public/brand"
  echo "✓ /brand copiado para a raiz"
fi

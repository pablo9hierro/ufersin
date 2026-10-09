# Migração Railway → Hetzner

Tudo pronto pra rodar assim que a VPS existir. Ver o plano completo em
`no-no-tenho-csc-golden-twilight.md` (Claude plans) pro contexto e o
passo a passo de DNS/cutover.

## O que já está pronto aqui
- `docker-compose.yml` — os 6 serviços + Caddy (proxy reverso com HTTPS
  automático), rede interna Docker (chamada serviço-a-serviço não sai
  da VPS, mais rápido e sem custo de egress).
- `Caddyfile` — roteamento por domínio. **Subdomínios são sugestão**
  (`api.resolutoo.com`, `loja-api.resolutoo.com`, etc) — confirmar antes
  do cutover de DNS de verdade.
- `env/*.env` — env vars reais de cada serviço, já traduzidas pra rede
  interna (`http://ecommerce-api:8080` em vez do domínio Railway).
  **NUNCA commitar** (`.gitignore` já protege `env/*.env`).
- Backup completo do Supabase em
  `C:\Users\pablo\AppData\Local\Temp\hetzner-migration\supabase_full_backup_*.sql`
  (scratchpad local, feito antes de qualquer coisa, por precaução).
- Dockerfile novo do `assistant-ia`
  (`a-vrtek-gente/backend/Dockerfile` — não existia antes).

## Repos que o compose builda (ajustar os paths se clonar em outro lugar)
- `ufersin-api` → `../backend` (Dockerfile.runtime, este repo)
- `ecommerce-api` → `../ecommerce/backend` (Dockerfile, este repo)
- `jubilados-api` / `ouvir` → `pablo9hierro/ouvir` (`jubilados/`) — por
  padrão espera clonado em `../../ouvir`; sobrescreva com
  `OUVIR_REPO_PATH=/caminho/pra/ouvir`
- `assistant-ia` → `pablo9hierro/a-vrtek-gente` (`backend/`) — por
  padrão `../../a-vrtek-gente`; sobrescreva com `A_VRTEK_GENTE_REPO_PATH`
- `evolution-go` → imagem pública, sem build

## Quando a VPS existir
```bash
# na VPS (Ubuntu 24.04), depois de instalar docker + docker compose plugin:
git clone https://github.com/pablo9hierro/ufersin.git
git clone https://github.com/pablo9hierro/ouvir.git
git clone https://github.com/pablo9hierro/a-vrtek-gente.git
# copiar hetzner/env/*.env pra cá via scp (NUNCA via git)

cd ufersin/hetzner
docker compose up -d --build
docker compose ps          # confere os 6 + caddy "Up"
docker compose logs -f      # acompanha o boot de cada um
```
Depois: testar cada domínio com o IP direto (`curl -H "Host: resolutoo.com" http://<ip>`)
antes de mudar o DNS de verdade. Só então cortar o DNS e, depois de um
tempo estável, desligar o projeto no Railway.

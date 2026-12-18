# Rodoletas

A plataforma SaaS que vende o "Ecommerce" (motor multi-tenant em `ecommerce/`,
uma cópia multi-tenant do ecommerce retrofitada pra atender centenas de lojas — ver
`ecommerce/README-TENANCY.md`). A Rodoletas em si **não é uma loja** — é a
landing, o cadastro/checkout, o dashboard do assinante e o onboarding que
provisiona automaticamente um Tenant novo dentro do motor.

```
backend/       Rust + Axum + SQLx — assinatura, auth, dashboard, onboarding
frontend/      Vite + React + TS + Tailwind v4 + Framer Motion — landing, área logada
ecommerce/     motor de e-commerce multi-tenant (o que a Rodoletas vende)
supabase/      (não usado ainda por este app — reservado pra integração futura)
```

## Fluxo completo

Cadastro/login usam o Auth nativo do Supabase (e-mail+senha com
confirmação de e-mail de verdade) e são separados da escolha de plano —
ver `ARQUITETURA.md` §6 pro desenho completo.

```
Landing (/) -> Escolher plano (#planos) -> /cadastro?plano=X (conta + plano já atrelado)
  OU Landing -> /cadastro (conta sem plano) -> Dashboard -> /planos -> /assinar?plano=X
  -> /assinar (forma de pagamento) -> Pagamento (Pix ou cartão) -> /obrigado (polling de status)
  -> Onboarding (/onboarding) -> POST /internal/provision-tenant no motor
  -> Dashboard (/dashboard) -> "Entrar no painel da loja" (ecommerce/frontend)
```

- **Planos**: Essential R$60, Management R$250, Premium R$350 — mesmos
  planos/preços definidos no motor (`ecommerce/backend/migrations/0005_tenancy.sql`).
- **Pagamento**: Mercado Pago (preapproval / checkout hospedado) é o gateway
  padrão das assinaturas Resolutoo quando `MP_ACCESS_TOKEN` está setado.
  AbacatePay fica como fallback se só `ABACATEPAY_API_KEY` existir — ver
  `backend/src/gateway.rs`. Sem nenhum token, tudo roda em modo mock.
  Script de smoke: `node scripts/test-mp-subscription.mjs` (token via env).
- **Onboarding -> Tenant**: ao finalizar o onboarding, este backend chama
  `POST /internal/provision-tenant` no motor de e-commerce (chave
  compartilhada `ECOMMERCE_INTERNAL_KEY`/`INTERNAL_API_KEY`), que cria
  Organization + Tenant + Subscription + o admin da loja numa unica
  transação. O admin da loja usa o **mesmo e-mail e senha** da conta
  Rodoletas (o hash Argon2 é reaproveitado, a senha em si nunca trafega) —
  ver `backend/src/routes/onboarding.rs`.

## Rodar tudo local

Precisa de Docker Desktop e Node 22+. Rust não precisa estar instalado.

```bash
npm install --prefix local     # uma vez
node local/setup.mjs           # sobe tudo (a primeira vez compila e demora)
node local/setup.mjs status    # health checks
node local/setup.mjs down      # para (os dados ficam nos volumes)
```

| O quê | Endereço |
| --- | --- |
| Plataforma (landing, cadastro, painel do assinante) | http://localhost:5174 |
| Super Admin (`superadmin@resolutoo.local` / `resolutoo123`) | http://localhost:5174/login |
| Vitrine demo | http://localhost:5173/?tenant=resolutoo-demo |
| Painel da loja demo (`admin@resolutoo-demo.com` / `admin123`) | http://localhost:5173/admin/login?tenant=resolutoo-demo |
| Supabase Studio / e-mails locais | http://localhost:54323 / http://localhost:54324 |
| APIs (Swagger) | http://localhost:4000/api/docs , http://localhost:4001/api/docs |

Segredos locais são gerados em `local/.env` e `supabase/signing_keys.json` (fora do git).
As credenciais acima são só para desenvolvimento.

### Testes

```bash
node local/tests/rpc-contract.mjs        # frontend x funções do banco
node local/tests/e2e.mjs --restart       # fluxo completo (cria lojas de teste)
sh local/cargo.sh ecommerce/backend test # Rust, sem instalar Rust
sh local/cargo.sh backend test
(cd ecommerce/frontend && npx vitest run)
```

### Integrações

Todas começam em **modo simulado**: o fluxo roda inteiro, fica gravado no banco e
nada sai da máquina. O Super Admin troca para **real** em Integrações e informa as
credenciais. Modo real **não foi validado** com credenciais de nenhum provedor.
A 99Entrega não tem API pública: o modo real recusa até haver contrato.

### MCP

No painel da loja, **Ferramentas → Assistente (MCP)** cria um token com permissões.
HTTP: `POST http://localhost:4000/mcp` com `Authorization: Bearer <token>`.
stdio: `node mcp/stdio.mjs` com `RESOLUTOO_MCP_TOKEN` no ambiente.
Conectar ao ChatGPT exige publicar o motor em HTTPS e um fluxo OAuth, ainda não feito.

## Deploy

Os arquivos em `.github/workflows/`, `hetzner/` e `*/vercel.json` são do deploy
anterior e não foram testados nesta recuperação.

## O que ainda falta

- Variações de produto, adicionais, combos e produtos sob demanda (dias, limite diário, antecedência).
- Melhor Envio, PagSeguro e Stripe no checkout da vitrine (hoje: painel da loja).
- Validação das integrações em modo real e conexão pública do MCP.

- Domínio próprio por loja (hoje é só `<slug>.rodoletas.app`, e nem isso
  está de fato roteado ainda — é só o texto mostrado no dashboard).
- SSO de verdade entre a Rodoletas e o painel da loja (hoje é "mesmo
  e-mail/senha", não um token único) — e mesmo isso só passa a funcionar
  quando `ecommerce/supabase/sunset_admin_auth.sql` for portado pra
  respeitar tenant (Fase 1B do motor, ver `ecommerce/README-TENANCY.md`).
- Sincronizar upgrade/downgrade de plano com o valor cobrado de verdade no
  gateway (hoje só troca o plano localmente — ver o TODO em
  `backend/src/routes/me.rs`).

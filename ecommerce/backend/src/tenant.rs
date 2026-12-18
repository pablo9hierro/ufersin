use sqlx::{PgPool, Postgres, Transaction};

use crate::error::AppError;

/// Branding/config that used to live as global env vars in AppState
/// (STORE_PICKUP_ADDRESS, a instância de WhatsApp) — now per-tenant, since a
/// single shared deploy serves every tenant's store at once.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Tenant {
    pub id: String,
    pub name: String,
    pub whatsapp_instance: String,
    pub pickup_address: String,
}

/// Payment gateway flags + token synced from Servitrine platform
/// (`POST /internal/sync-payment-credentials`). Token never leaves the server.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TenantPayment {
    pub forma_pagamento: String,
    pub plataforma_pagamento: Option<String>,
    pub plataforma_credenciais: Option<serde_json::Value>,
}

impl TenantPayment {
    pub fn mp_access_token(&self) -> Option<&str> {
        if self.forma_pagamento != "plataforma" {
            return None;
        }
        if self.plataforma_pagamento.as_deref() != Some("mercado_pago") {
            return None;
        }
        self.plataforma_credenciais
            .as_ref()
            .and_then(|v| v.get("token"))
            .and_then(|t| t.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// `user_id` da conta Mercado Pago do tenant (mesmo JSON do OAuth) --
    /// exigido pela API de Stores do Point (`/users/{user_id}/stores`).
    /// Gravado pelo OAuth como `serde_json::Value` cru (pode vir número ou
    /// string dependendo da resposta da Mercado Pago) -- aceita os dois,
    /// mesmo tratamento já usado pro `id` de pagamento em `mercadopago_link.rs`.
    pub fn mp_user_id(&self) -> Option<String> {
        self.mp_access_token()?;
        match self.plataforma_credenciais.as_ref()?.get("user_id")? {
            serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }

    pub fn online_provider(&self) -> Option<&'static str> {
        if self.forma_pagamento != "plataforma" {
            return None;
        }
        match self.plataforma_pagamento.as_deref() {
            Some("mercado_pago") if self.mp_access_token().is_some() => Some("mercado_pago"),
            _ => None,
        }
    }
}

pub async fn load_tenant(pool: &PgPool, tenant_id: &str) -> Result<Tenant, AppError> {
    sqlx::query_as(
        "SELECT id, name, whatsapp_instance, pickup_address FROM tenants WHERE id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Internal("tenant not found".to_string()))
}

/// Reject staff JWTs / sessions when Servitrine marked the store offline
/// (`suspenso` / `cancelado` via `/internal/set-tenant-status`).
pub const LOJA_OFFLINE_MSG: &str =
    "loja offline — assine novamente no Servitrine pra reativar o painel";

/// Tenants seedados por `seed::seed_demo_tenants`, expostos sem senha em
/// `routes::demo::demo_tokens` pra qualquer visitante ver o painel. O
/// frontend já bloqueia escrita neles (`isSeededDemoTenant` em
/// `frontend/src/lib/api.ts`), mas isso é só UX — uma chamada direta contra
/// o backend (curl, devtools, bot) passava reto e gravava dado real e
/// permanente num tenant público. `ensure_tenant_active` já é o único ponto
/// por onde toda extração de tenant autenticado (JWT ou sessão Sunset)
/// passa, então é aqui que a escrita é barrada -- não espalhado rota por
/// rota.
const DEMO_TENANT_SLUGS: [&str; 2] = ["demo-ecommerce", "demo-eletronica"];

pub async fn ensure_tenant_active(
    pool: &PgPool,
    tenant_id: &str,
    method: &axum::http::Method,
) -> Result<(), AppError> {
    let is_mutation = !matches!(
        *method,
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    );
    ensure_tenant_not_suspended_and(pool, tenant_id, is_mutation).await
}

/// Mesma checagem de `ensure_tenant_active` (loja suspensa/cancelada
/// derruba a sessão igual), mas SEM o bloqueio de escrita na demo seedada --
/// uso restrito a rotas onde a escrita é a própria funcionalidade sendo
/// demonstrada e não persiste dado que colide com cliente real (ver
/// `routes::admin::simulate_assistant_ia_message` e as duas rotas de
/// gerenciar conversa: telefone sempre sintético "5500...", nunca um número
/// de verdade). Achado em auditoria: sem isso, "Enviar" no botão "Novo
/// Chat" da demo `/admin/chat` batia nesse mesmo bloqueio pensado pra
/// impedir escrita de CATÁLOGO/PEDIDO na loja seedada, e devolvia um 401
/// "invalid or expired session" confuso (o fallback pra sessão Sunset
/// legada mascarava o 403 real de `ensure_tenant_active`).
pub async fn ensure_tenant_active_allow_assistant_ia_demo_write(
    pool: &PgPool,
    tenant_id: &str,
) -> Result<(), AppError> {
    ensure_tenant_not_suspended_and(pool, tenant_id, false).await
}

async fn ensure_tenant_not_suspended_and(
    pool: &PgPool,
    tenant_id: &str,
    block_demo_write: bool,
) -> Result<(), AppError> {
    let status: Option<(String, String)> =
        sqlx::query_as("SELECT status, slug FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_optional(pool)
            .await?;
    let Some((status, slug)) = status else {
        return Err(AppError::Unauthorized(LOJA_OFFLINE_MSG.to_string()));
    };
    if matches!(status.as_str(), "suspenso" | "cancelado") {
        return Err(AppError::Unauthorized(LOJA_OFFLINE_MSG.to_string()));
    }
    if block_demo_write && DEMO_TENANT_SLUGS.contains(&slug.as_str()) {
        return Err(AppError::Forbidden(
            "demo é somente leitura".to_string(),
        ));
    }
    Ok(())
}

/// Resolve qual tenant é dono de uma conta Mercado Pago pelo `user_id` da
/// própria Mercado Pago (vem no corpo do webhook) — é como o webhook
/// compartilhado (uma URL só, todo tenant) descobre de qual loja é o
/// pagamento, sem precisar de nada além do que a Mercado Pago já manda.
/// Nunca confundir com o `user_id` da conta da PLATAFORMA (assinaturas) —
/// essa fica só em `ufersin/backend`, este backend nem tem acesso a ela.
pub async fn tenant_by_mp_user_id(pool: &PgPool, mp_user_id: &str) -> Result<Option<(String, String)>, AppError> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT id, plataforma_credenciais->>'token' AS token FROM tenants \
         WHERE forma_pagamento = 'plataforma' AND plataforma_pagamento = 'mercado_pago' \
           AND plataforma_credenciais->>'user_id' = $1",
    )
    .bind(mp_user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn load_tenant_payment(pool: &PgPool, tenant_id: &str) -> Result<TenantPayment, AppError> {
    sqlx::query_as(
        "SELECT forma_pagamento, plataforma_pagamento, plataforma_credenciais \
         FROM tenants WHERE id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Internal("tenant not found".to_string()))
}

/// Public storefront catalog — resolve tenant by URL slug (no JWT).
/// Suspended/canceled stores are hidden (404) so a dead tenant never
/// leaks products. `vender_externamente` is enforced on the Rodoletas
/// tenant-config + frontend shell, not here (that flag lives outside
/// this schema).
pub async fn tenant_for_slug(pool: &PgPool, slug: &str) -> Result<Tenant, AppError> {
    let normalized = slug.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(AppError::NotFound("tenant not found".to_string()));
    }
    sqlx::query_as(
        "SELECT id, name, whatsapp_instance, pickup_address FROM tenants \
         WHERE slug = $1 AND status NOT IN ('suspenso', 'cancelado')",
    )
    .bind(&normalized)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("tenant not found".to_string()))
}

/// Resolves the tenant that owns a given order — used by the public.rs
/// endpoints (Pix, WhatsApp notifications, route computation) which take
/// only an order id and run before any login, so there's no JWT/session to
/// read a tenant_id from. The order id itself is already this flow's
/// authorization boundary (same as before this refactor); this just adds
/// *which* tenant's branding/WhatsApp instance to use alongside it.
pub async fn tenant_for_order(pool: &PgPool, order_id: &str) -> Result<Tenant, AppError> {
    sqlx::query_as(
        "SELECT t.id, t.name, t.whatsapp_instance, t.pickup_address \
         FROM tenants t JOIN orders o ON o.tenant_id = t.id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("order not found".to_string()))
}

/// E-mail cadastrado pelo lojista no onboarding Servitrine (`organizations.email`).
/// Usado como `payer.email` do Pix Mercado Pago: essa API (transparente, sem
/// redirecionar o cliente pro Mercado Pago) nunca envia nada pro endereço —
/// é só um campo que a Mercado Pago exige em formato de e-mail real pra
/// aceitar a cobrança (ver `mercadopago::create_pix_charge`). O comprovante
/// de verdade pro cliente já vai por WhatsApp, então usar o e-mail do
/// próprio lojista aqui é seguro e evita pedir e-mail do cliente no balcão.
pub async fn organization_email_for_tenant(pool: &PgPool, tenant_id: &str) -> Result<Option<String>, AppError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT o.email FROM organizations o JOIN tenants t ON t.organization_id = o.id WHERE t.id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(email,)| email).filter(|e| !e.trim().is_empty()))
}

/// Resolves which tenant a given WhatsApp instance name belongs to —
/// used by the webhook handler, which receives events from every tenant's
/// instance (and every motoboy's) on one shared endpoint and has to figure
/// out which tenant's orders to touch. Instance names of the form
/// "motoboy-<id>" aren't tenant instances themselves; callers should look
/// the motoboy up and use their order's tenant instead (see webhooks.rs).
pub async fn tenant_for_instance(pool: &PgPool, instance: &str) -> Result<Option<Tenant>, AppError> {
    let tenant = sqlx::query_as(
        "SELECT id, name, whatsapp_instance, pickup_address FROM tenants WHERE whatsapp_instance = $1",
    )
    .bind(instance)
    .fetch_optional(pool)
    .await?;
    Ok(tenant)
}

/// Opens a transaction scoped to `tenant_id`: every tenant-owned table has
/// RLS policy `tenant_id = current_setting('app.tenant_id')` (see
/// migrations/0005_tenancy.sql — not FORCEd locally, so this is prep for
/// Supabase rather than a live backstop today), and this is what sets that
/// session variable. `set_config(..., is_local => true)` only takes effect
/// inside a transaction and is automatically unset at COMMIT/ROLLBACK —
/// required so a pooled connection can never leak one request's tenant
/// scope into the next request that reuses it.
///
/// Use this instead of `&state.pool` for any query touching a tenant-owned
/// table. The `WHERE tenant_id = $N` filters already written throughout the
/// handlers are what actually enforces isolation for this backend's own
/// traffic right now — keep writing them regardless of this.
pub async fn tenant_tx<'p>(pool: &'p PgPool, tenant_id: &str) -> Result<Transaction<'p, Postgres>, AppError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

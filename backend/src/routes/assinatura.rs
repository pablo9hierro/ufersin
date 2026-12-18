use axum::{extract::Path, extract::State, Json};
use serde::{Deserialize, Serialize};

use crate::auth::AuthSubscriber;
use crate::coupons;
use crate::error::AppError;
use crate::gateway::{self, BillingCycle, PaymentMethod};
use crate::mercadopago;
use crate::plans;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct AssinarPlanoInput {
    pub plano: String,
    #[serde(default = "default_method")]
    pub metodo: PaymentMethod,
    /// mensal (default) | semestral (6 meses com 5% de desconto).
    #[serde(default = "default_cycle")]
    pub ciclo: String,
    /// Cupom opcional — validado e aplicado só no servidor.
    pub cupom: Option<String>,
    /// Ignorado de propósito se o cliente mandar (anti-tamper).
    #[serde(default)]
    pub valor: Option<f64>,
    #[serde(default)]
    pub amount: Option<f64>,
    #[serde(default)]
    pub price: Option<f64>,
}
fn default_method() -> PaymentMethod {
    PaymentMethod::Cartao
}
fn default_cycle() -> String {
    "mensal".to_string()
}

#[derive(Debug, Serialize)]
pub struct AssinaturaCriada {
    pub id: String,
    /// Always null for platform Assinar — payment is on-site (no MP redirect).
    pub checkout_url: Option<String>,
    pub pix_qr_code: Option<String>,
    pub pix_qr_base64: Option<String>,
    /// Homologação — front pode oferecer "Simular pagamento".
    pub sandbox: bool,
    pub valor_mensal: f64,
    pub valor_cobrado: f64,
    /// `pix` | `card` | `done`
    pub payment_step: String,
}

/// Atrela um plano à conta já existente e dispara cobrança **on-site**
/// (Pix QR ou passo cartão). Nunca redireciona pra mercadopago.com.br.
pub async fn assinar_plano(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<AssinarPlanoInput>,
) -> Result<Json<AssinaturaCriada>, AppError> {
    // Qualquer valor enviado pelo cliente é descartado.
    let _ignored = (body.valor, body.amount, body.price);

    let cycle = BillingCycle::parse(&body.ciclo)
        .ok_or_else(|| AppError::BadRequest("ciclo inválido — use mensal ou semestral".to_string()))?;

    let list_monthly = plans::monthly_price(&state.pool, &body.plano).await?;

    let row: Option<(
        String,
        String,
        String,
        Option<f64>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT loja_nome, email, status, valor_mensal, mp_preapproval_id, gateway, \
         onboarding_status, tenant_id, plan_code, slug, documento, vertical FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (
        loja_nome,
        email,
        status,
        existing_monthly,
        prev_ext_id,
        prev_gateway,
        onboarding_status,
        tenant_id,
        old_plan,
        slug,
        documento,
        vertical_atual,
    ) = row.ok_or_else(|| AppError::NotFound("conta não encontrada — finalize o cadastro primeiro".to_string()))?;
    if status == "ativo" {
        return Err(AppError::BadRequest("essa conta já tem uma assinatura ativa".to_string()));
    }

    // Ramo é irreversível depois que a loja existe: cada vertical tem seu
    // próprio painel, vitrine e conjunto de features, e o dado de um não faz
    // sentido no outro. Sem esta trava, um tenant de assistência técnica
    // podia reassinar num plano de ecommerce (ou o contrário) e acabar com
    // as features erradas liberadas e telas do ramo errado no painel.
    // Assinatura nova (ainda sem tenant) segue livre -- o ramo vai ser o do
    // plano escolhido, resolvido no onboarding por plans::vertical_for.
    if tenant_id.is_some() {
        if let Some(atual) = vertical_atual.as_deref().filter(|v| !v.trim().is_empty()) {
            let novo = plans::vertical_for(&state.pool, &body.plano).await?;
            if novo != atual {
                return Err(AppError::BadRequest(
                    "esse plano é de outro ramo — a loja já foi criada e o ramo não pode ser trocado. \
                     Escolha um plano do mesmo ramo da sua loja."
                        .to_string(),
                ));
            }
        }
    }

    // Reuse pending subscription when switching Pix ↔ cartão (same plan pricing).
    // 'pausado' também reaproveita: é a loja vencida, dentro da janela de 3
    // dias úteis de tolerância (ver billing.rs) -- pagar aqui tem que honrar
    // o MESMO valor_mensal já travado, nunca recalcular pelo preço/cupom
    // atual (isso só volta a valer se a janela expirar e ela virar 'cancelado').
    // Só reaproveita o valor travado reassinando o MESMO plano (troca de
    // Pix<->cartão) -- sem o `old_plan == body.plano`, pedir um plano
    // DIFERENTE enquanto pendente/pausado herdava por engano o preço
    // congelado do plano antigo em vez de recalcular pelo de tabela do
    // plano novo (bug real: quebrava a mesma regra de "muda de plano perde
    // o valor congelado" que já vale certo em mudar_plano).
    let reuse_pending = matches!(status.as_str(), "pendente" | "pausado")
        && existing_monthly.is_some()
        && old_plan.as_deref() == Some(body.plano.as_str());

    let cupom_code = body
        .cupom
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase());

    let monthly = if reuse_pending {
        existing_monthly.unwrap_or(list_monthly)
    } else if let Some(ref code) = cupom_code {
        let (after, _) = coupons::redeem_on_subscribe(&state.pool, &claims.sub, &body.plano, code).await?;
        after
    } else {
        list_monthly
    };

    let valor = gateway::charge_amount(monthly, cycle);
    let gateway_kind = gateway::resolve_gateway_kind(&state);
    let reason = format!(
        "Assinatura Servitrine ({}/{}) — {}",
        body.plano,
        cycle.as_str(),
        loja_nome.trim()
    );

    // Drop previous pending charge when switching payment method (best-effort).
    if reuse_pending {
        if let (Some(ext_id), Some(gw)) = (prev_ext_id.as_ref(), prev_gateway.as_ref()) {
            gateway::cancel(&state, gw, ext_id).await;
        }
    }

    let mut charge = gateway::create_subscription(
        &state,
        gateway_kind,
        &reason,
        email.trim(),
        &body.plano,
        valor,
        cycle,
        &claims.sub,
        body.metodo,
    )
    .await?;
    // Hard guarantee: never hand a hosted-checkout URL to the front.
    charge.checkout_url = None;

    // Pix must always include copia-e-cola (or base64). Never leave the FE on "Gerando QR".
    // Never coerce a Pix request into the card step.
    if matches!(body.metodo, PaymentMethod::Pix) {
        let qr_empty = charge.pix_qr_code.as_deref().unwrap_or("").is_empty()
            && charge.pix_qr_base64.as_deref().unwrap_or("").is_empty();
        if charge.payment_step != "pix" || qr_empty {
            return Err(AppError::BadRequest(
                "não foi possível gerar o QR Pix — tente novamente".to_string(),
            ));
        }
    } else if charge.payment_step == "pix"
        && charge.pix_qr_code.as_deref().unwrap_or("").is_empty()
        && charge.pix_qr_base64.as_deref().unwrap_or("").is_empty()
    {
        return Err(AppError::BadRequest(
            "cobrança Pix criada sem QR — tente novamente ou use cartão".to_string(),
        ));
    }

    // Always pendente until Pix paid / card charged / simular — so Assinar can
    // render on-site payment UI (never auto-activate on create).
    // NEVER wipe store/onboarding data on re-subscribe: only flip status + plan.
    let status = "pendente";
    let has_store = tenant_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some()
        || slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some()
        || documento
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some()
        || onboarding_status == "provisionado";
    let onboarding = onboarding_for_resubscribe(
        &onboarding_status,
        has_store,
        old_plan.as_deref(),
        &body.plano,
    );

    sqlx::query(
        "UPDATE subscribers SET plan_code = $1, gateway = $2, valor_mensal = $3, billing_cycle = $4, status = $5, \
         onboarding_status = $6, mp_preapproval_id = $7, updated_at = now() WHERE id = $8",
    )
    .bind(&body.plano)
    .bind(gateway_kind)
    .bind(monthly)
    .bind(cycle.as_str())
    .bind(status)
    .bind(onboarding)
    .bind(&charge.external_id)
    .bind(&claims.sub)
    .execute(&state.pool)
    .await?;

    Ok(Json(AssinaturaCriada {
        id: claims.sub,
        checkout_url: None,
        pix_qr_code: charge.pix_qr_code,
        pix_qr_base64: charge.pix_qr_base64,
        sandbox: charge.sandbox || gateway::sandbox_mode(&state),
        valor_mensal: monthly,
        valor_cobrado: valor,
        payment_step: charge.payment_step,
    }))
}

#[derive(Debug, Serialize)]
pub struct StatusAssinatura {
    pub status: String,
    pub onboarding_status: String,
    pub sandbox: bool,
}

pub async fn status_assinatura(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<StatusAssinatura>, AppError> {
    let sandbox = gateway::sandbox_mode(&state);
    let synced = sync_pending_subscription_payment(&state, &id).await?;
    let Some((status, onboarding_status)) = synced else {
        return Err(AppError::NotFound("assinatura não encontrada".to_string()));
    };

    Ok(Json(StatusAssinatura {
        status,
        onboarding_status,
        sandbox,
    }))
}

pub async fn simular_pagamento(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<StatusAssinatura>, AppError> {
    if !gateway::sandbox_mode(&state) {
        return Err(AppError::BadRequest(
            "simulação só disponível em homologação (MP TEST-… / mock)".to_string(),
        ));
    }

    let row: Option<(Option<String>, String, Option<String>, String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT mp_preapproval_id, status, gateway, onboarding_status, slug, plan_code, tenant_id \
             FROM subscribers WHERE id = $1",
        )
            .bind(&claims.sub)
            .fetch_optional(&state.pool)
            .await?;

    let (preapproval_id, status_atual, gateway_kind, onboarding_status, slug, plan_code, tenant_id) =
        row.ok_or_else(|| AppError::NotFound("assinatura não encontrada".to_string()))?;

    if status_atual == "ativo" {
        let has_store = slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some()
            || tenant_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some();
        let fixed = onboarding_after_activate(&onboarding_status, has_store);
        if fixed != onboarding_status {
            let _ = sqlx::query(
                "UPDATE subscribers SET onboarding_status = $1, updated_at = now() WHERE id = $2",
            )
            .bind(fixed)
            .bind(&claims.sub)
            .execute(&state.pool)
            .await;
        }
        return Ok(Json(StatusAssinatura {
            status: "ativo".to_string(),
            onboarding_status: fixed.to_string(),
            sandbox: true,
        }));
    }
    if !matches!(status_atual.as_str(), "pendente" | "sem_assinatura" | "cancelado") {
        return Err(AppError::BadRequest(format!(
            "não é possível simular pagamento com status '{status_atual}'"
        )));
    }

    if let (Some(ext_id), Some(gw)) = (preapproval_id.as_ref(), gateway_kind.as_ref()) {
        let _ = gateway::simulate_payment(&state, gw, ext_id).await;
    }

    let has_store = slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some()
        || tenant_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
    let novo_onboarding = onboarding_after_activate(&onboarding_status, has_store);

    sqlx::query(
        "UPDATE subscribers SET status = 'ativo', onboarding_status = $1, updated_at = now() WHERE id = $2",
    )
    .bind(novo_onboarding)
    .bind(&claims.sub)
    .execute(&state.pool)
    .await?;

    if let Some(slug) = slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) = crate::routes::onboarding::sync_ecommerce_tenant_status_with_plan(
            &state,
            slug,
            "ativo",
            plan_code.as_deref(),
        )
        .await
        {
            tracing::warn!("sync ecommerce tenant online after simulate failed: {e:?}");
        }
    }

    Ok(Json(StatusAssinatura {
        status: "ativo".to_string(),
        onboarding_status: novo_onboarding.to_string(),
        sandbox: true,
    }))
}

#[derive(Debug, Serialize)]
pub struct CancelarPendenteResult {
    pub status: String,
}

/// Abandona tentativa de pagamento (`pendente`) — cancela no gateway (best-effort)
/// e volta a conta pra `sem_assinatura` pra o lojista poder escolher outro plano.
pub async fn cancelar_pendente(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<CancelarPendenteResult>, AppError> {
    let row: Option<(Option<String>, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT mp_preapproval_id, status, gateway, slug FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;

    let (preapproval_id, status, gateway_kind, slug) =
        row.ok_or_else(|| AppError::NotFound("conta não encontrada".to_string()))?;

    if status != "pendente" {
        return Err(AppError::BadRequest(format!(
            "só é possível cancelar tentativa com status pendente (atual: {status})"
        )));
    }

    if let (Some(ext_id), Some(gw)) = (preapproval_id.as_ref(), gateway_kind.as_ref()) {
        gateway::cancel(&state, gw, ext_id).await;
    }

    // Preserve provisionado / tenant data — only abandon the pending charge.
    sqlx::query(
        "UPDATE subscribers SET status = 'sem_assinatura', \
         onboarding_status = CASE \
           WHEN tenant_id IS NOT NULL AND NULLIF(trim(tenant_id), '') IS NOT NULL THEN 'provisionado' \
           WHEN slug IS NOT NULL AND NULLIF(trim(slug), '') IS NOT NULL THEN 'provisionado' \
           WHEN onboarding_status = 'provisionado' THEN 'provisionado' \
           ELSE 'aguardando_pagamento' \
         END, \
         mp_preapproval_id = NULL, updated_at = now() WHERE id = $1",
    )
    .bind(&claims.sub)
    .execute(&state.pool)
    .await?;

    if let Some(slug) = slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) =
            crate::routes::onboarding::sync_ecommerce_tenant_status(&state, slug, "sem_assinatura").await
        {
            tracing::warn!("sync ecommerce tenant after cancel-pending failed: {e:?}");
        }
    }

    Ok(Json(CancelarPendenteResult {
        status: "sem_assinatura".to_string(),
    }))
}

/// Decide onboarding_status when starting (re)subscribe payment.
/// Absolute rule: never downgrade a provisioned store back to full onboarding
/// unless this is a plan **upgrade** that needs complementary fields.
/// `has_store` = tenant_id OR slug OR documento OR already provisionado.
pub(crate) fn onboarding_for_resubscribe(
    current_onboarding: &str,
    has_store: bool,
    old_plan: Option<&str>,
    new_plan: &str,
) -> &'static str {
    let store_ready = has_store || current_onboarding == "provisionado";
    if !store_ready {
        return "aguardando_pagamento";
    }
    let upgrading = old_plan
        .map(|o| plans::is_upgrade(o, new_plan))
        .unwrap_or(false);
    if upgrading {
        // Complementary onboarding after pay (FE prefills; no wipe / re-provision).
        "aguardando_onboarding"
    } else {
        // Same plan (or downgrade): skip onboarding entirely after pay.
        "provisionado"
    }
}

/// After payment succeeds: restore `provisionado` whenever the store already
/// exists (tenant_id / slug). Recovers stuck `aguardando_onboarding` after
/// cancel+re-sub same plan. Upgrade complementary still works because
/// `onboarding_for_resubscribe` only sets aguardando_onboarding while pending;
/// once paid with an existing store we treat the shop as provisioned and the
/// FE (`postPayRedirect` / Meu plano) owns any leftover field collection.
pub(crate) fn onboarding_after_activate(current: &str, has_store: bool) -> &'static str {
    if has_store {
        return "provisionado";
    }
    match current {
        "aguardando_pagamento" | "" => "aguardando_onboarding",
        "provisionado" => "provisionado",
        "aguardando_onboarding" => "aguardando_onboarding",
        _ => "aguardando_onboarding",
    }
}

fn subscriber_has_store(slug: Option<&str>, tenant_id: Option<&str>) -> bool {
    slug.map(str::trim).filter(|s| !s.is_empty()).is_some()
        || tenant_id.map(str::trim).filter(|s| !s.is_empty()).is_some()
}

/// Flip `pendente` → `ativo` and unlock onboarding. Shared by poll, webhook, `/api/me`.
pub async fn activate_paid_subscriber(
    state: &AppState,
    id: &str,
    onboarding_status: &str,
    slug: Option<&str>,
    tenant_id: Option<&str>,
    plan_code: Option<&str>,
    payment_external_id: Option<&str>,
) -> Result<(String, String), AppError> {
    let novo_onboarding =
        onboarding_after_activate(onboarding_status, subscriber_has_store(slug, tenant_id));

    // "cancelado" incluído: sem isso, lojista que cancelou e assinou de novo
    // tinha o pagamento aprovado pela Mercado Pago mas o UPDATE não batia
    // linha nenhuma (status ficava travado em "cancelado" pra sempre, sem
    // erro nenhum) — /api/me nunca reportava ativo, então o site nunca
    // redirecionava pra /onboarding ou /meu-plano depois de pagar de novo.
    // 'pausado' incluído: é o estado de "assinatura vencida, dentro da
    // janela de tolerância de 3 dias úteis" (ver billing.rs) -- pagar
    // dentro da janela tem que reativar exatamente como pendente/cancelado
    // reativam, senão o pagamento da renovação nunca reflete no banco.
    if let Some(ext) = payment_external_id.map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query(
            "UPDATE subscribers SET status = 'ativo', onboarding_status = $1, \
             mp_preapproval_id = COALESCE(NULLIF(trim(mp_preapproval_id), ''), $2), \
             billing_grace_until = NULL, last_billed_at = now(), \
             next_billing_at = now() + CASE WHEN billing_cycle = 'semestral' THEN INTERVAL '6 months' ELSE INTERVAL '1 month' END, \
             updated_at = now() \
             WHERE id = $3 AND status IN ('pendente', 'sem_assinatura', 'cancelado', 'pausado')",
        )
        .bind(novo_onboarding)
        .bind(ext)
        .bind(id)
        .execute(&state.pool)
        .await?;
    } else {
        sqlx::query(
            "UPDATE subscribers SET status = 'ativo', onboarding_status = $1, \
             billing_grace_until = NULL, last_billed_at = now(), \
             next_billing_at = now() + CASE WHEN billing_cycle = 'semestral' THEN INTERVAL '6 months' ELSE INTERVAL '1 month' END, \
             updated_at = now() \
             WHERE id = $2 AND status IN ('pendente', 'sem_assinatura', 'cancelado', 'pausado')",
        )
        .bind(novo_onboarding)
        .bind(id)
        .execute(&state.pool)
        .await?;
    }

    // Fatura de renovação em aberto pra esse assinante vira "paga" (best
    // effort — não falha a ativação se não houver nenhuma).
    let _ = sqlx::query(
        "UPDATE subscriber_invoices SET status = 'pago', paid_at = now() \
         WHERE subscriber_id = $1 AND status = 'pendente'",
    )
    .bind(id)
    .execute(&state.pool)
    .await;

    // Idempotent: if already ativo, still fix onboarding_status when stuck on aguardando_pagamento.
    sqlx::query(
        "UPDATE subscribers SET onboarding_status = $1, updated_at = now() \
         WHERE id = $2 AND status = 'ativo' AND onboarding_status = 'aguardando_pagamento'",
    )
    .bind(novo_onboarding)
    .bind(id)
    .execute(&state.pool)
    .await?;

    if let Some(slug) = slug.map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) = crate::routes::onboarding::sync_ecommerce_tenant_status_with_plan(
            state,
            slug,
            "ativo",
            plan_code,
        )
        .await
        {
            tracing::warn!("sync ecommerce tenant after activate failed: {e:?}");
        }
    }

    Ok(("ativo".to_string(), novo_onboarding.to_string()))
}

/// If subscriber is still `pendente` but gateway already shows paid, activate.
/// Used by status poll and `/api/me` so closing the Pix tab cannot leave them stuck.
pub async fn sync_pending_subscription_payment(
    state: &AppState,
    id: &str,
) -> Result<Option<(String, String)>, AppError> {
    let row: Option<(
        Option<String>,
        String,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT mp_preapproval_id, status, gateway, onboarding_status, slug, plan_code, tenant_id \
         FROM subscribers WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((preapproval_id, status_atual, gateway_kind, onboarding_status, slug, plan_code, tenant_id)) =
        row
    else {
        return Ok(None);
    };

    if status_atual == "ativo" {
        let fixed = onboarding_after_activate(
            &onboarding_status,
            subscriber_has_store(slug.as_deref(), tenant_id.as_deref()),
        );
        if fixed != onboarding_status.as_str() {
            let _ = sqlx::query(
                "UPDATE subscribers SET onboarding_status = $1, updated_at = now() WHERE id = $2",
            )
            .bind(fixed)
            .bind(id)
            .execute(&state.pool)
            .await;
            return Ok(Some(("ativo".to_string(), fixed.to_string())));
        }
        return Ok(Some((
            "ativo".to_string(),
            onboarding_status,
        )));
    }

    // "cancelado" incluído: lojista que cancelou e assinou de novo precisa
    // poder reativar por aqui — sem isso, o poll via /assinatuas/{id}/status
    // nunca via o pagamento aprovado pra quem tinha status=cancelado.
    // "pausado" incluído: assinatura vencida dentro da janela de tolerância
    // (ver billing.rs) — a tela persistente de cobrança no painel da loja
    // faz poll aqui pra saber quando o Pix da renovação foi pago.
    if !matches!(status_atual.as_str(), "pendente" | "sem_assinatura" | "cancelado" | "pausado") {
        return Ok(Some((status_atual, onboarding_status)));
    }

    let (Some(preapproval_id), Some(gateway_kind)) = (preapproval_id, gateway_kind) else {
        return Ok(Some((status_atual, onboarding_status)));
    };

    let gw_status = gateway::get_status(state, &gateway_kind, &preapproval_id).await?;
    let paid = matches!(
        gw_status.as_str(),
        "authorized" | "PAID" | "ACTIVE" | "active" | "paid" | "COMPLETED" | "completed"
    );
    if !paid {
        return Ok(Some((status_atual, onboarding_status)));
    }

    let (st, onb) = activate_paid_subscriber(
        state,
        id,
        &onboarding_status,
        slug.as_deref(),
        tenant_id.as_deref(),
        plan_code.as_deref(),
        Some(&preapproval_id),
    )
    .await?;
    Ok(Some((st, onb)))
}

/// Activate from a confirmed Mercado Pago payment id (webhook path).
pub async fn activate_from_mp_payment_id(
    state: &AppState,
    payment_id: &str,
) -> Result<bool, AppError> {
    let snap = mercadopago::fetch_payment_snapshot(state, payment_id).await?;
    if !matches!(snap.status.as_str(), "approved" | "authorized") {
        tracing::info!(
            payment_id = %snap.id,
            status = %snap.status,
            "mp webhook: payment not approved yet — ignore"
        );
        return Ok(false);
    }

    let mpix = format!("{}{}", mercadopago::PIX_ID_PREFIX, snap.id);
    let pay = format!("{}{}", mercadopago::PAY_ID_PREFIX, snap.id);

    let row: Option<(String, String, String, Option<String>, Option<String>, Option<String>)> =
        if let Some(ref ext) = snap.external_reference {
            sqlx::query_as(
                "SELECT id, status, onboarding_status, slug, tenant_id, plan_code \
                 FROM subscribers \
                 WHERE id = $1 OR mp_preapproval_id = $2 OR mp_preapproval_id = $3 \
                 ORDER BY CASE WHEN id = $1 THEN 0 ELSE 1 END \
                 LIMIT 1",
            )
            .bind(ext)
            .bind(&mpix)
            .bind(&pay)
            .fetch_optional(&state.pool)
            .await?
        } else {
            sqlx::query_as(
                "SELECT id, status, onboarding_status, slug, tenant_id, plan_code \
                 FROM subscribers WHERE mp_preapproval_id = $1 OR mp_preapproval_id = $2 \
                 LIMIT 1",
            )
            .bind(&mpix)
            .bind(&pay)
            .fetch_optional(&state.pool)
            .await?
        };

    let Some((id, status, onboarding, slug, tenant_id, plan_code)) = row else {
        tracing::warn!(
            payment_id = %snap.id,
            external_reference = ?snap.external_reference,
            "mp webhook: no subscriber matched — ignored"
        );
        return Ok(false);
    };

    if status == "ativo" && onboarding != "aguardando_pagamento" {
        return Ok(true);
    }

    let ext_id = if snap.status == "approved" || snap.id.chars().all(|c| c.is_ascii_digit()) {
        // Prefer stored prefix: Pix payments use mpix-, card pay-
        // Keep existing mp_preapproval_id if already set; pass mpix as default.
        Some(mpix.as_str())
    } else {
        Some(mpix.as_str())
    };

    activate_paid_subscriber(
        state,
        &id,
        &onboarding,
        slug.as_deref(),
        tenant_id.as_deref(),
        plan_code.as_deref(),
        ext_id,
    )
    .await?;

    tracing::info!(
        subscriber_id = %id,
        payment_id = %snap.id,
        "mp webhook: subscriber activated after approved payment"
    );
    Ok(true)
}

#[derive(Debug, Serialize)]
pub struct FaturaPendente {
    /// "ativo" (nada pendente) | "pausado" (vencida, dentro da janela de
    /// tolerância) | "cancelado" (janela estourada, cupom perdido).
    pub status: String,
    pub valor: f64,
    pub ciclo: String,
    pub loja_nome: String,
    pub grace_until: Option<chrono::DateTime<chrono::Utc>>,
    pub pix_qr_code: Option<String>,
    pub pix_qr_base64: Option<String>,
}

/// Tela persistente de cobrança do painel da loja (AdminLayout do motor,
/// `ecommerce/frontend`) não tem o JWT de assinante da plataforma — só o
/// token de admin da loja. Público por slug, mesmo nível de exposição que
/// `tenant_config` (nenhum dado sensível, só o necessário pra mostrar o
/// QR e o prazo).
pub async fn fatura_por_slug(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<FaturaPendente>, AppError> {
    let row: Option<(String, String, String, f64, String, Option<chrono::DateTime<chrono::Utc>>)> =
        sqlx::query_as(
            "SELECT id, loja_nome, status, valor_mensal, billing_cycle, billing_grace_until \
             FROM subscribers WHERE slug = $1",
        )
        .bind(&slug)
        .fetch_optional(&state.pool)
        .await?;

    let Some((subscriber_id, loja_nome, status, valor, ciclo, grace_until)) = row else {
        return Err(AppError::NotFound("loja não encontrada".to_string()));
    };

    if status != "pausado" {
        return Ok(Json(FaturaPendente {
            status,
            valor,
            ciclo,
            loja_nome,
            grace_until: None,
            pix_qr_code: None,
            pix_qr_base64: None,
        }));
    }

    // Sincroniza ativamente com o Mercado Pago -- não depende só do webhook
    // (mesma lógica de sync_pending_subscription_payment, reaproveitada).
    if let Some((new_status, _)) = sync_pending_subscription_payment(&state, &subscriber_id).await? {
        if new_status == "ativo" {
            return Ok(Json(FaturaPendente {
                status: new_status,
                valor,
                ciclo,
                loja_nome,
                grace_until: None,
                pix_qr_code: None,
                pix_qr_base64: None,
            }));
        }
    }

    let invoice: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT pix_qr_code, pix_qr_base64 FROM subscriber_invoices \
         WHERE subscriber_id = $1 AND status = 'pendente' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&subscriber_id)
    .fetch_optional(&state.pool)
    .await?;

    let (pix_qr_code, pix_qr_base64) = invoice.unwrap_or((None, None));

    Ok(Json(FaturaPendente {
        status: "pausado".to_string(),
        valor,
        ciclo,
        loja_nome,
        grace_until,
        pix_qr_code,
        pix_qr_base64,
    }))
}

/// Gera um Pix NOVO pra fatura vencida (o QR original pode ter expirado no
/// Mercado Pago) -- sempre pelo valor JÁ TRAVADO (`valor_mensal`), nunca
/// recalcula por cupom/preço atual. Só funciona em 'pausado' (dentro da
/// janela de tolerância); depois de 'cancelado' o lojista reassina pelo
/// painel normal (servitrine.pages.dev), a preço de tabela do momento.
pub async fn pagar_fatura_por_slug(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<FaturaPendente>, AppError> {
    let row: Option<(String, String, String, f64, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>)> =
        sqlx::query_as(
            "SELECT id, loja_nome, status, valor_mensal, billing_cycle, email, mp_preapproval_id, billing_grace_until \
             FROM subscribers WHERE slug = $1",
        )
        .bind(&slug)
        .fetch_optional(&state.pool)
        .await?;

    let Some((subscriber_id, loja_nome, status, valor, ciclo_str, email, prev_ext_id, grace_until)) = row else {
        return Err(AppError::NotFound("loja não encontrada".to_string()));
    };

    if status != "pausado" {
        return Err(AppError::BadRequest(
            "essa assinatura não está aguardando pagamento de renovação".to_string(),
        ));
    }

    let cycle = BillingCycle::parse(&ciclo_str).unwrap_or(BillingCycle::Mensal);
    let reason = format!("Renovação Servitrine ({}) — {}", cycle.as_str(), loja_nome.trim());

    if let Some(ext_id) = prev_ext_id.as_deref().filter(|s| !s.is_empty()) {
        gateway::cancel(&state, "mercadopago", ext_id).await;
    }

    let charge = gateway::create_subscription(
        &state,
        "mercadopago",
        &reason,
        email.trim(),
        "",
        valor,
        cycle,
        &subscriber_id,
        PaymentMethod::Pix,
    )
    .await?;

    sqlx::query(
        "UPDATE subscriber_invoices SET status = 'expirado' \
         WHERE subscriber_id = $1 AND status = 'pendente'",
    )
    .bind(&subscriber_id)
    .execute(&state.pool)
    .await?;

    sqlx::query(
        "INSERT INTO subscriber_invoices (id, subscriber_id, amount, billing_cycle, status, gateway, external_id, due_date, pix_qr_code, pix_qr_base64) \
         VALUES ($1, $2, $3, $4, 'pendente', 'mercadopago', $5, now(), $6, $7)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&subscriber_id)
    .bind(valor)
    .bind(cycle.as_str())
    .bind(&charge.external_id)
    .bind(&charge.pix_qr_code)
    .bind(&charge.pix_qr_base64)
    .execute(&state.pool)
    .await?;

    // Nunca mexe em billing_grace_until aqui -- gerar QR novo não pode
    // estender o prazo de tolerância além dos 3 dias úteis originais.
    sqlx::query("UPDATE subscribers SET mp_preapproval_id = $1, updated_at = now() WHERE id = $2")
        .bind(&charge.external_id)
        .bind(&subscriber_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(FaturaPendente {
        status: "pausado".to_string(),
        valor,
        ciclo: cycle.as_str().to_string(),
        loja_nome,
        grace_until,
        pix_qr_code: charge.pix_qr_code,
        pix_qr_base64: charge.pix_qr_base64,
    }))
}

#[cfg(test)]
mod tests {
    use super::{onboarding_after_activate, onboarding_for_resubscribe};

    #[test]
    fn new_subscriber_awaits_payment() {
        assert_eq!(
            onboarding_for_resubscribe("aguardando_pagamento", false, None, "essential"),
            "aguardando_pagamento"
        );
    }

    #[test]
    fn same_plan_resubscribe_keeps_provisionado() {
        assert_eq!(
            onboarding_for_resubscribe("provisionado", true, Some("essential"), "essential"),
            "provisionado"
        );
    }

    #[test]
    fn upgrade_resubscribe_needs_complementary() {
        assert_eq!(
            onboarding_for_resubscribe("provisionado", true, Some("essential"), "management"),
            "aguardando_onboarding"
        );
        assert_eq!(
            onboarding_for_resubscribe("provisionado", true, Some("essential"), "premium"),
            "aguardando_onboarding"
        );
    }

    #[test]
    fn downgrade_resubscribe_skips_onboarding() {
        assert_eq!(
            onboarding_for_resubscribe("provisionado", true, Some("premium"), "essential"),
            "provisionado"
        );
    }

    #[test]
    fn tenant_id_alone_counts_as_store_ready() {
        assert_eq!(
            onboarding_for_resubscribe("aguardando_pagamento", true, Some("essential"), "essential"),
            "provisionado"
        );
    }

    #[test]
    fn activate_restores_provisionado_when_store_exists() {
        assert_eq!(
            onboarding_after_activate("aguardando_onboarding", true),
            "provisionado"
        );
        assert_eq!(
            onboarding_after_activate("aguardando_pagamento", true),
            "provisionado"
        );
    }

    #[test]
    fn activate_new_store_awaits_onboarding() {
        assert_eq!(
            onboarding_after_activate("aguardando_pagamento", false),
            "aguardando_onboarding"
        );
    }
}

#[derive(Debug, Deserialize)]
pub struct PagarCartaoInput {
    pub card_number: String,
    pub card_holder: String,
    pub exp_month: String,
    pub exp_year: String,
    pub cvv: String,
    /// Aceitar cobrança recorrente em débito automático — opcional, default false.
    #[serde(default)]
    pub auto_debit: bool,
    pub card_token: Option<String>,
}

/// Cobra cartão **on-site** (sem redirect MP) e ativa a assinatura.
pub async fn pagar_cartao(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<PagarCartaoInput>,
) -> Result<Json<StatusAssinatura>, AppError> {
    let row: Option<(
        String,
        String,
        Option<String>,
        f64,
        String,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT email, status, gateway, COALESCE(valor_mensal, 0), billing_cycle, plan_code, \
         onboarding_status, slug, tenant_id FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;

    let (email, status, gateway_kind, valor_mensal, billing_cycle, plan_code, onboarding_status, slug, tenant_id) =
        row.ok_or_else(|| AppError::NotFound("conta não encontrada".to_string()))?;

    if status != "pendente" {
        return Err(AppError::BadRequest(format!(
            "pagamento com cartão só com assinatura pendente (atual: {status})"
        )));
    }

    let cycle = BillingCycle::parse(&billing_cycle).unwrap_or(BillingCycle::Mensal);
    let amount = gateway::charge_amount(valor_mensal, cycle);
    let plan = plan_code.unwrap_or_else(|| "essential".to_string());
    let reason = format!("Assinatura Servitrine ({}/{})", plan, cycle.as_str());

    let payment_id = mercadopago::pay_onsite_card(
        &state,
        email.trim(),
        amount,
        &claims.sub,
        &reason,
        &body.card_number,
        &body.card_holder,
        &body.exp_month,
        &body.exp_year,
        &body.cvv,
        body.card_token.as_deref(),
        body.auto_debit,
    )
    .await?;

    let gw = gateway_kind.unwrap_or_else(|| "mercadopago".to_string());
    let has_store = slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some()
        || tenant_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
    let novo_onboarding = onboarding_after_activate(&onboarding_status, has_store);

    sqlx::query(
        "UPDATE subscribers SET status = 'ativo', onboarding_status = $1, mp_preapproval_id = $2, \
         gateway = $3, updated_at = now() WHERE id = $4",
    )
    .bind(novo_onboarding)
    .bind(&payment_id)
    .bind(&gw)
    .bind(&claims.sub)
    .execute(&state.pool)
    .await?;

    if let Some(slug) = slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) = crate::routes::onboarding::sync_ecommerce_tenant_status_with_plan(
            &state,
            slug,
            "ativo",
            Some(plan.as_str()),
        )
        .await
        {
            tracing::warn!("sync ecommerce after card pay failed: {e:?}");
        }
    }

    Ok(Json(StatusAssinatura {
        status: "ativo".to_string(),
        onboarding_status: novo_onboarding.to_string(),
        sandbox: gateway::sandbox_mode(&state),
    }))
}

use axum::{extract::Path, extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};

use crate::auth::AuthSubscriber;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct OnboardingInput {
    pub nome_loja: String,
    #[serde(default)]
    pub categoria: String,
    #[serde(default)]
    pub whatsapp: String,
    pub endereco: String,
    #[serde(default)]
    pub endereco_numero: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default = "default_color")]
    pub cor_principal: String,
    #[serde(default)]
    pub banner_url: Option<String>,
    pub slug: String,

    // Etapa 1 (Servitrine /onboarding) — painel liberado após provision.
    pub documento: String,
    pub tipo_documento: String, // 'cnpj' | 'cpf'
    #[serde(default)]
    pub instagram: Option<String>,
    #[serde(default)]
    pub facebook: Option<String>,
    #[serde(default = "default_true")]
    pub vender_externamente: bool,
    /// Loja vende produtos para maiores de 18 — ativa consentimento checkout_mais18.
    #[serde(default)]
    pub vende_mais_18: bool,
    /// Vitrine: só aceita retirada no local (sem entrega/frete/motoboy).
    #[serde(default)]
    pub apenas_retirada: bool,
    /// Ramo eletrônica: coleta do aparelho a reparar é cortesia (não cobra frete de ida).
    #[serde(default)]
    pub coleta_gratis: bool,
    /// Ramo eletrônica: entrega do aparelho já reparado é cortesia (não cobra frete de volta).
    #[serde(default)]
    pub entrega_reparado_gratis: bool,
    /// Pagamento de pedidos de retirada só no ato da retirada na loja.
    #[serde(default)]
    pub pagamento_na_retirada: bool,
    /// Entrega só com Pix já pago no checkout.
    #[serde(default)]
    pub entrega_somente_pix: bool,
    /// Modo pagamento manual (confirmação offline; sem QR Pix no checkout).
    #[serde(default)]
    pub pagamento_manual: bool,
    /// Motor genérico (opcional): lojista oferece serviços além de produtos.
    #[serde(default)]
    pub oferece_servicos: bool,
    /// Pedidos avançam pela tela de cozinha em vez de /admin/pedidos.
    #[serde(default)]
    pub precisa_tela_cozinha: bool,
    /// Entrega feita por motoboy próprio (fila do motoboy) em vez de terceiro/99pop.
    #[serde(default)]
    pub tem_motoboy_proprio: bool,
    /// Loja vai precisar de conta de usuário vendedor (PDV).
    #[serde(default)]
    pub precisa_vendedor: bool,
    /// Guarda-chuva perguntado no onboarding: a loja vai ter funcionário
    /// (motoboy/vendedor/garçom/cozinha). QUAIS deles é decidido depois no
    /// admin da loja (/admin/funcionarios, ver routes/internal.rs) — os três
    /// booleanos acima não são mais editados pela plataforma.
    #[serde(default)]
    pub tem_funcionarios: bool,
    /// "restaurante" | "loja" — decide rótulo (garçom x vendedor) e quais
    /// preferências de funcionário aparecem no admin da loja.
    #[serde(default = "default_estilo_operacao")]
    pub estilo_operacao: String,
    /// "manual" | "automatico" (Uber Direct) -- só relevante quando não tem
    /// motoboy próprio. Cobre entrega de pedidos e, no ramo eletrônica,
    /// coleta/entrega de aparelho em reparo.
    #[serde(default)]
    pub entrega_terceirizada_modo: Option<String>,
    /// Quando oferece serviço, também atende a domicílio (além de presencial).
    #[serde(default)]
    pub atende_domicilio: bool,

    // WhatsApp: só a flag aqui; QR connect fica na etapa 2 do painel da loja.
    #[serde(default = "default_true")]
    pub whatsapp_habilitado: bool,
    #[serde(default = "default_forma_pagamento")]
    pub forma_pagamento: String, // 'manual' | 'plataforma'
    #[serde(default)]
    pub plataforma_pagamento: Option<String>, // 'mercado_pago'
    #[serde(default)]
    pub plataforma_credenciais: Option<serde_json::Value>,
    /// Estilo de vitrine: ufersin | burgerbite | burgerhouse | editorial
    #[serde(default = "default_layout_style")]
    pub layout_style: String,
    /// Aceito no corpo só por compatibilidade com clientes antigos, mas
    /// IGNORADO: o ramo real vem do plano assinado (`plans::vertical_for`).
    /// Ver comentário no handler -- deixar o cliente escolher aqui permitia
    /// assinar um ramo e receber o outro.
    #[serde(default = "default_vertical")]
    #[allow(dead_code)]
    pub vertical: String,
}
fn default_color() -> String {
    "#0f5132".to_string()
}
fn default_true() -> bool {
    true
}
fn default_forma_pagamento() -> String {
    "manual".to_string()
}
fn default_layout_style() -> String {
    "ufersin".to_string()
}
fn default_vertical() -> String {
    "ecommerce".to_string()
}
fn default_estilo_operacao() -> String {
    "loja".to_string()
}
/// Normaliza o que veio do formulário — qualquer coisa fora do CHECK da
/// migration 0039 vira o padrão em vez de estourar erro de banco.
fn normalize_estilo_operacao(s: &str) -> String {
    if s == "restaurante" { "restaurante".to_string() } else { "loja".to_string() }
}

#[derive(Debug, Serialize)]
struct ProvisionRequest<'a> {
    organization_name: &'a str,
    organization_email: &'a str,
    tenant_name: &'a str,
    tenant_slug: &'a str,
    theme_primary_color: &'a str,
    whatsapp_instance: String,
    pickup_address: &'a str,
    plan_code: &'a str,
    admin_email: &'a str,
    admin_password_hash: &'a str,
    admin_name: &'a str,
    vertical: &'a str,
}

#[derive(Debug, Deserialize)]
struct ProvisionResponse {
    tenant_id: String,
}

#[derive(Debug, Serialize)]
pub struct OnboardingOutput {
    pub tenant_id: String,
    pub slug: String,
    pub admin_login_hint: String,
}

/// Último passo do fluxo Landing -> Checkout -> Onboarding -> "Entrar no
/// Ecommerce": chama o motor de e-commerce (POST /internal/provision-tenant
/// lá) pra criar Organization+Tenant+Subscription+Admin automaticamente, e
/// grava o tenant_id aqui. Só roda uma vez por assinante — se já tem
/// tenant_id, o motor já foi provisionado antes (idempotência simples via
/// checagem do estado local, não da chamada em si).
pub async fn onboarding(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<OnboardingInput>,
) -> Result<Json<OnboardingOutput>, AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal(
            "ECOMMERCE_INTERNAL_URL/ECOMMERCE_INTERNAL_KEY not configured on this backend".to_string(),
        ));
    }

    let row: Option<(String, String, String, Option<String>, Option<String>, Option<String>, String, Option<serde_json::Value>)> = sqlx::query_as(
        "SELECT loja_nome, responsavel_nome, email, password_hash, tenant_id, plan_code, status, plataforma_credenciais FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (loja_nome_atual, responsavel_nome, email, password_hash, tenant_id_atual, plan_code, status, plataforma_credenciais_atual) =
        row.ok_or_else(|| AppError::NotFound("assinante não encontrado".to_string()))?;
    let Some(password_hash) = password_hash else {
        return Err(AppError::Internal("assinante sem senha cadastrada — cadastro incompleto".to_string()));
    };

    if status != "ativo" {
        return Err(AppError::BadRequest("o pagamento ainda não foi confirmado — aguarde antes de finalizar o onboarding".to_string()));
    }
    if let Some(tenant_id) = tenant_id_atual {
        return Ok(Json(OnboardingOutput { tenant_id, slug: body.slug, admin_login_hint: email }));
    }
    let Some(plan_code) = plan_code else {
        return Err(AppError::Internal("assinante sem plano — assine um plano antes do onboarding".to_string()));
    };

    let slug = body.slug.trim().to_lowercase();
    if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::BadRequest("o slug/subdomínio só pode ter letras minúsculas, números e hífen".to_string()));
    }
    if body.nome_loja.trim().is_empty() {
        return Err(AppError::BadRequest("nome da empresa é obrigatório".to_string()));
    }
    if body.endereco.trim().is_empty() {
        return Err(AppError::BadRequest("endereço é obrigatório".to_string()));
    }
    // O RAMO VEM DO PLANO ASSINADO, nunca do corpo da requisição. Antes o
    // vertical era campo livre, escolhido num seletor solto do onboarding
    // sem relação nenhuma com o plano comprado -- dava pra assinar o plano
    // de assistência técnica e terminar com uma loja de ecommerce (e
    // vice-versa), exatamente a mistura que não pode existir: cada ramo tem
    // seu painel, sua vitrine e suas features. `vertical_for` já rejeita
    // plano inexistente/inativo, então isso nunca cai num default calado.
    let vertical = crate::plans::vertical_for(&state.pool, &plan_code).await?;
    // Módulo eletrônicos não usa o sistema de temas do motor genérico —
    // só valida layout_style pro ramo que realmente usa (evita exigir um
    // campo sem sentido no onboarding do outro ramo).
    if vertical == "ecommerce" && !matches!(body.layout_style.as_str(), "ufersin" | "burgerbite" | "burgerhouse" | "editorial") {
        return Err(AppError::BadRequest(
            "layout_style deve ser ufersin, burgerbite, burgerhouse ou editorial".to_string(),
        ));
    }
    validate_essential_fields(&body, plataforma_credenciais_atual.as_ref())?;

    // Instância de WhatsApp única por tenant (spec: "cada Tenant deverá
    // possuir SUA PRÓPRIA INSTÂNCIA") — deriva do slug, que já é único.
    let whatsapp_instance = format!("loja-{slug}");
    let pickup = match body.endereco_numero.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => format!("{}, {}", body.endereco.trim(), n),
        None => body.endereco.trim().to_string(),
    };
    let categoria = if body.categoria.trim().is_empty() {
        "Outro"
    } else {
        body.categoria.trim()
    };
    let instagram = body
        .instagram
        .as_deref()
        .map(|s| s.trim().trim_start_matches('@'))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let facebook = body
        .facebook
        .as_deref()
        .map(|s| s.trim().trim_start_matches('@'))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payload = ProvisionRequest {
        organization_name: body.nome_loja.trim(),
        organization_email: email.trim(),
        tenant_name: body.nome_loja.trim(),
        tenant_slug: &slug,
        theme_primary_color: &body.cor_principal,
        whatsapp_instance,
        pickup_address: &pickup,
        plan_code: &plan_code,
        admin_email: email.trim(),
        admin_password_hash: &password_hash,
        admin_name: responsavel_nome.trim(),
        vertical: &vertical,
    };

    let resp = state
        .http
        .post(format!("{}/internal/provision-tenant", state.ecommerce_internal_url.trim_end_matches('/')))
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("motor de e-commerce inacessível: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        tracing::error!("provision-tenant failed: {status} {text}");
        return Err(AppError::Internal(format!("não foi possível provisionar a loja (status {status})")));
    }

    let parsed: ProvisionResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("provision-tenant parse error: {e}")))?;

    sqlx::query(
        "UPDATE subscribers SET tenant_id = $1, slug = $2, categoria = $3, endereco = $4, logo_url = $5, \
         cor_principal = $6, banner_url = $7, loja_nome = $8, whatsapp = $9, onboarding_status = 'provisionado', \
         documento = $11, tipo_documento = $12, vender_externamente = $13, whatsapp_habilitado = $14, \
         forma_pagamento = COALESCE($15, forma_pagamento), \
         plataforma_pagamento = COALESCE($16, plataforma_pagamento), \
         plataforma_credenciais = COALESCE($17, plataforma_credenciais), \
         layout_style = $18, instagram = $19, endereco_numero = $20, vende_mais_18 = $21, \
         facebook = $22, apenas_retirada = $23, pagamento_na_retirada = $24, \
         entrega_somente_pix = $25, pagamento_manual = $26, vertical = $27, \
         coleta_gratis = $28, entrega_reparado_gratis = $29, oferece_servicos = $30, \
         precisa_tela_cozinha = $31, tem_motoboy_proprio = $32, precisa_vendedor = $33, \
         atende_domicilio = $34, entrega_terceirizada_modo = $35, \
         tem_funcionarios = $36, estilo_operacao = $37, updated_at = now() \
         WHERE id = $10",
    )
    .bind(&parsed.tenant_id)
    .bind(&slug)
    .bind(categoria)
    .bind(body.endereco.trim())
    .bind(&body.logo_url)
    .bind(&body.cor_principal)
    .bind(&body.banner_url)
    .bind(if body.nome_loja.trim().is_empty() { &loja_nome_atual } else { body.nome_loja.trim() })
    .bind(body.whatsapp.trim())
    .bind(&claims.sub)
    .bind(body.documento.trim())
    .bind(&body.tipo_documento)
    .bind(body.vender_externamente)
    .bind(body.whatsapp_habilitado)
    .bind(&body.forma_pagamento)
    .bind(&body.plataforma_pagamento)
    .bind(&body.plataforma_credenciais)
    .bind(&body.layout_style)
    .bind(&instagram)
    .bind(body.endereco_numero.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(body.vende_mais_18)
    .bind(&facebook)
    .bind(body.apenas_retirada)
    .bind(body.pagamento_na_retirada)
    .bind(body.entrega_somente_pix)
    .bind(body.pagamento_manual)
    .bind(&vertical)
    // Cortesia de deslocamento só existe se a loja faz deslocamento --
    // `apenas_retirada` marcado zera as duas, senão ficaria gravado um
    // "grátis" que nunca é consultado e reaparece confuso se o lojista
    // desmarcar "apenas retirada" depois.
    .bind(!body.apenas_retirada && body.coleta_gratis)
    .bind(!body.apenas_retirada && body.entrega_reparado_gratis)
    .bind(body.oferece_servicos)
    .bind(body.precisa_tela_cozinha)
    .bind(body.tem_motoboy_proprio)
    .bind(body.precisa_vendedor)
    .bind(body.oferece_servicos && body.atende_domicilio)
    .bind(&body.entrega_terceirizada_modo)
    .bind(body.tem_funcionarios)
    .bind(normalize_estilo_operacao(&body.estilo_operacao))
    .execute(&state.pool)
    .await?;

    // Push payment gateway credentials to ecommerce-api (best-effort) so Pix
    // create/refund can use the store Mercado Pago token.
    if let Err(e) = sync_store_payment_credentials(
        &state,
        &slug,
        &body.forma_pagamento,
        body.plataforma_pagamento.as_deref(),
        body.plataforma_credenciais.as_ref(),
    )
    .await
    {
        tracing::warn!("sync-payment-credentials after onboarding failed: {e:?}");
    }

    // Necessidade operacional (checkboxes) libera motoboy/funcionários
    // independente do plano — ver sync_feature_flags.
    if let Err(e) = sync_feature_flags(
        &state,
        &slug,
        body.tem_motoboy_proprio,
        body.precisa_vendedor || body.tem_motoboy_proprio || body.precisa_tela_cozinha,
    )
    .await
    {
        tracing::warn!("sync-feature-flags after onboarding failed: {e:?}");
    }

    if body.entrega_terceirizada_modo.is_some() && !body.tem_motoboy_proprio {
        if let Err(e) =
            sync_delivery_preference(&state, &slug, body.entrega_terceirizada_modo.as_deref()).await
        {
            tracing::warn!("sync-delivery-preference after onboarding failed: {e:?}");
        }
    }

    Ok(Json(OnboardingOutput { tenant_id: parsed.tenant_id, slug, admin_login_hint: email }))
}

fn digits_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn valid_cpf(raw: &str) -> bool {
    let cpf = digits_only(raw);
    if cpf.len() != 11 || cpf.chars().all(|c| c == cpf.as_bytes()[0] as char) {
        return false;
    }
    let calc = |base: &str, factor: u32| -> u32 {
        let mut sum = 0u32;
        for (i, ch) in base.chars().enumerate() {
            sum += ch.to_digit(10).unwrap_or(0) * (factor - i as u32);
        }
        let rest = (sum * 10) % 11;
        if rest == 10 { 0 } else { rest }
    };
    let d1 = calc(&cpf[..9], 10);
    let d2 = calc(&cpf[..10], 11);
    d1 == cpf[9..10].parse().unwrap_or(99) && d2 == cpf[10..11].parse().unwrap_or(99)
}

fn valid_cnpj(raw: &str) -> bool {
    let cnpj = digits_only(raw);
    if cnpj.len() != 14 || cnpj.chars().all(|c| c == cnpj.as_bytes()[0] as char) {
        return false;
    }
    let calc = |base: &str, weights: &[u32]| -> u32 {
        let mut sum = 0u32;
        for (i, w) in weights.iter().enumerate() {
            sum += base.chars().nth(i).and_then(|c| c.to_digit(10)).unwrap_or(0) * w;
        }
        let rest = sum % 11;
        if rest < 2 { 0 } else { 11 - rest }
    };
    let w1 = [5u32, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    let w2 = [6u32, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    let d1 = calc(&cnpj[..12], &w1);
    let d2 = calc(&cnpj[..13], &w2);
    d1 == cnpj[12..13].parse().unwrap_or(99) && d2 == cnpj[13..14].parse().unwrap_or(99)
}

/// `plataforma_credenciais_atual`: valor JÁ SALVO no banco (gravado pelo
/// callback OAuth — ver mercadopago_oauth.rs), nunca o do corpo da
/// requisição. Desde que o Access Token passou a vir só via OAuth, o
/// navegador nunca tem (nem deveria ter) o token pra mandar de volta aqui.
fn validate_essential_fields(
    body: &OnboardingInput,
    plataforma_credenciais_atual: Option<&serde_json::Value>,
) -> Result<(), AppError> {
    if body.documento.trim().is_empty() {
        return Err(AppError::BadRequest("CNPJ ou CPF é obrigatório".to_string()));
    }
    if !matches!(body.tipo_documento.as_str(), "cnpj" | "cpf") {
        return Err(AppError::BadRequest("tipo_documento deve ser 'cnpj' ou 'cpf'".to_string()));
    }
    let doc_ok = if body.tipo_documento == "cpf" {
        valid_cpf(&body.documento)
    } else {
        valid_cnpj(&body.documento)
    };
    if !doc_ok {
        return Err(AppError::BadRequest(format!(
            "{} inválido — confira os dígitos",
            body.tipo_documento.to_uppercase()
        )));
    }
    // Lojista payments: Mercado Pago only — Access Token required on first onboarding.
    if body.forma_pagamento != "plataforma" {
        return Err(AppError::BadRequest(
            "informe o Access Token do Mercado Pago pra receber pagamentos na loja".to_string(),
        ));
    }
    if body.plataforma_pagamento.as_deref() != Some("mercado_pago") {
        return Err(AppError::BadRequest(
            "pagamentos da loja usam apenas Mercado Pago".to_string(),
        ));
    }
    let token_ok = plataforma_credenciais_atual
        .and_then(|v| v.get("token"))
        .and_then(|t| t.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !token_ok {
        return Err(AppError::BadRequest(
            "Access Token do Mercado Pago é obrigatório".to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct EditOnboardingInput {
    #[serde(default)]
    pub categoria: Option<String>,
    #[serde(default)]
    pub whatsapp: Option<String>,
    #[serde(default)]
    pub endereco: Option<String>,
    #[serde(default)]
    pub endereco_numero: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub cor_principal: Option<String>,
    #[serde(default)]
    pub documento: Option<String>,
    #[serde(default)]
    pub tipo_documento: Option<String>,
    #[serde(default)]
    pub instagram: Option<String>,
    #[serde(default)]
    pub facebook: Option<String>,
    #[serde(default)]
    pub vender_externamente: Option<bool>,
    #[serde(default)]
    pub vende_mais_18: Option<bool>,
    #[serde(default)]
    pub apenas_retirada: Option<bool>,
    #[serde(default)]
    pub coleta_gratis: Option<bool>,
    #[serde(default)]
    pub entrega_reparado_gratis: Option<bool>,
    #[serde(default)]
    pub pagamento_na_retirada: Option<bool>,
    #[serde(default)]
    pub entrega_somente_pix: Option<bool>,
    #[serde(default)]
    pub pagamento_manual: Option<bool>,
    #[serde(default)]
    pub whatsapp_habilitado: Option<bool>,
    #[serde(default)]
    pub forma_pagamento: Option<String>,
    #[serde(default)]
    pub plataforma_pagamento: Option<String>,
    #[serde(default)]
    pub plataforma_credenciais: Option<serde_json::Value>,
    #[serde(default)]
    pub nome_loja: Option<String>,
    #[serde(default)]
    pub layout_style: Option<String>,
    #[serde(default)]
    pub landing_headline: Option<String>,
    #[serde(default)]
    pub landing_sub: Option<String>,
    #[serde(default)]
    pub landing_badge: Option<String>,
    #[serde(default)]
    pub landing_highlights: Option<serde_json::Value>,
    #[serde(default)]
    pub landing_texts: Option<serde_json::Value>,
    #[serde(default)]
    pub oferece_servicos: Option<bool>,
    #[serde(default)]
    pub precisa_tela_cozinha: Option<bool>,
    #[serde(default)]
    pub tem_motoboy_proprio: Option<bool>,
    #[serde(default)]
    pub precisa_vendedor: Option<bool>,
    /// Guarda-chuva de /meu-plano (ver OnboardingInput). Os três booleanos
    /// acima continuam aceitos aqui só por compatibilidade com clientes
    /// antigos — quem os edita hoje é o admin da loja (routes/internal.rs).
    #[serde(default)]
    pub tem_funcionarios: Option<bool>,
    #[serde(default)]
    pub estilo_operacao: Option<String>,
    #[serde(default)]
    pub landing_hero_image_url: Option<String>,
    #[serde(default)]
    pub cart_fab_style: Option<String>,
    #[serde(default)]
    pub cart_fab_animate: Option<bool>,
    #[serde(default)]
    pub atende_domicilio: Option<bool>,
    #[serde(default)]
    pub entrega_terceirizada_modo: Option<String>,
}

/// Edição pós-onboarding (/meu-plano) — atualiza os mesmos campos, mas
/// NUNCA chama provision-tenant de novo (o tenant já existe). Só campos
/// enviados são trocados; omitidos ficam como já estavam (COALESCE), pra
/// não exigir o formulário inteiro repreenchido a cada pequena edição.
pub async fn editar_onboarding(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(mut body): Json<EditOnboardingInput>,
) -> Result<Json<serde_json::Value>, AppError> {
    // slug/tenant_id are NULL until first-time onboarding provisions the store.
    // Decode as Option — a non-null String here caused "database error" for
    // merchants mid-onboarding (ativo + aguardando_onboarding, no slug yet).
    let row: Option<(Option<String>, String, Option<String>, bool, bool)> = sqlx::query_as(
        "SELECT tenant_id, status, slug, whatsapp_habilitado, \
         COALESCE(NULLIF(trim(plataforma_credenciais->>'token'), ''), NULL) IS NOT NULL \
         FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (_tenant_id, status, slug_opt, was_whatsapp_on, has_existing_creds) =
        row.ok_or_else(|| AppError::NotFound("assinante não encontrado".to_string()))?;
    let slug = slug_opt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_string();
    // Só slug prova que a loja foi provisionada -- tenant_id é preenchido
    // pelo mesmo UPDATE do onboarding() de hoje, mas lojas legadas
    // (vrtech/sunset/juete, anteriores ao modelo tenant-per-store) nunca
    // passaram por ali e ficam com tenant_id NULL pra sempre, mesmo ativas
    // e servindo tráfego real. subscriber_has_store() já trata slug-ou-
    // tenant_id como equivalentes; exigir os dois aqui bloqueava CADA
    // edição de preferência (layout, endereço, etc.) dessas lojas legadas.
    if slug.is_empty() {
        return Err(AppError::BadRequest(
            "conclua o cadastro da loja em /onboarding antes de editar preferências".to_string(),
        ));
    }
    if status != "ativo" {
        return Err(AppError::BadRequest("assinatura não está ativa".to_string()));
    }
    // Access Token do Mercado Pago NUNCA bloqueia a request inteira aqui --
    // editar layout/endereço/redes sociais não depende disso. Faltando
    // token, forma_pagamento="plataforma" já cai sozinho pra "manual" mais
    // abaixo (ver new_token_ok/has_existing_creds), sem impedir o resto da
    // edição de ser salvo.
    if let Some(td) = &body.tipo_documento {
        if !matches!(td.as_str(), "cnpj" | "cpf") {
            return Err(AppError::BadRequest("tipo_documento deve ser 'cnpj' ou 'cpf'".to_string()));
        }
    }
    if let Some(fp) = &body.forma_pagamento {
        if !matches!(fp.as_str(), "manual" | "plataforma") {
            return Err(AppError::BadRequest("forma_pagamento deve ser 'manual' ou 'plataforma'".to_string()));
        }
    }
    if let Some(pp) = &body.plataforma_pagamento {
        if pp.as_str() != "mercado_pago" {
            return Err(AppError::BadRequest(
                "pagamentos da loja usam apenas Mercado Pago".to_string(),
            ));
        }
    }

    // Online PIX only when credentials exist (new token or already saved).
    let new_token_ok = body
        .plataforma_credenciais
        .as_ref()
        .and_then(|v| v.get("token"))
        .and_then(|t| t.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if body.forma_pagamento.as_deref() == Some("plataforma") && !new_token_ok && !has_existing_creds {
        body.forma_pagamento = Some("manual".to_string());
    }

    if let Some(ls) = &body.layout_style {
        if !matches!(ls.as_str(), "ufersin" | "burgerbite" | "burgerhouse" | "editorial") {
            return Err(AppError::BadRequest(
                "layout_style deve ser ufersin, burgerbite, burgerhouse ou editorial".to_string(),
            ));
        }
    }
    if let Some(modo) = &body.entrega_terceirizada_modo {
        if !matches!(modo.as_str(), "manual" | "automatico") {
            return Err(AppError::BadRequest(
                "entrega_terceirizada_modo deve ser 'manual' ou 'automatico'".to_string(),
            ));
        }
    }
    if let Some(fab) = &body.cart_fab_style {
        if !matches!(fab.as_str(), "sacola" | "cart_icon") {
            return Err(AppError::BadRequest(
                "cart_fab_style deve ser 'sacola' ou 'cart_icon'".to_string(),
            ));
        }
    }

    let instagram = body.instagram.as_ref().map(|s| {
        let t = s.trim().trim_start_matches('@');
        t.to_string()
    });
    let facebook = body.facebook.as_ref().map(|s| {
        let t = s.trim().trim_start_matches('@');
        t.to_string()
    });

    sqlx::query(
        "UPDATE subscribers SET \
         categoria = COALESCE($1, categoria), whatsapp = COALESCE($2, whatsapp), endereco = COALESCE($3, endereco), \
         logo_url = COALESCE($4, logo_url), cor_principal = COALESCE($5, cor_principal), \
         documento = COALESCE($6, documento), tipo_documento = COALESCE($7, tipo_documento), \
         vender_externamente = COALESCE($8, vender_externamente), whatsapp_habilitado = COALESCE($9, whatsapp_habilitado), \
         forma_pagamento = COALESCE($10, forma_pagamento), plataforma_pagamento = COALESCE($11, plataforma_pagamento), \
         plataforma_credenciais = COALESCE($12, plataforma_credenciais), \
         loja_nome = COALESCE($13, loja_nome), layout_style = COALESCE($14, layout_style), \
         instagram = COALESCE($15, instagram), endereco_numero = COALESCE($16, endereco_numero), \
         vende_mais_18 = COALESCE($17, vende_mais_18), facebook = COALESCE($18, facebook), \
         landing_headline = COALESCE($19, landing_headline), landing_sub = COALESCE($20, landing_sub), \
         landing_badge = COALESCE($21, landing_badge), cart_fab_style = COALESCE($22, cart_fab_style), \
         cart_fab_animate = COALESCE($23, cart_fab_animate), \
         apenas_retirada = COALESCE($24, apenas_retirada), \
         pagamento_na_retirada = COALESCE($25, pagamento_na_retirada), \
         entrega_somente_pix = COALESCE($26, entrega_somente_pix), \
         pagamento_manual = COALESCE($27, pagamento_manual), \
         landing_hero_image_url = CASE \
           WHEN $28::text IS NULL THEN landing_hero_image_url \
           WHEN NULLIF($28, '') IS NULL THEN NULL \
           ELSE $28 END, \
         coleta_gratis = COALESCE($30, coleta_gratis), \
         entrega_reparado_gratis = COALESCE($31, entrega_reparado_gratis), \
         landing_highlights = COALESCE($32, landing_highlights), \
         landing_texts = COALESCE($33, landing_texts), \
         oferece_servicos = COALESCE($34, oferece_servicos), \
         precisa_tela_cozinha = COALESCE($35, precisa_tela_cozinha), \
         tem_motoboy_proprio = COALESCE($36, tem_motoboy_proprio), \
         precisa_vendedor = COALESCE($37, precisa_vendedor), \
         atende_domicilio = CASE \
           WHEN COALESCE($34, oferece_servicos) = false THEN false \
           ELSE COALESCE($38, atende_domicilio) END, \
         entrega_terceirizada_modo = COALESCE($39, entrega_terceirizada_modo), \
         tem_funcionarios = COALESCE($40, tem_funcionarios), \
         estilo_operacao = COALESCE($41, estilo_operacao), \
         onboarding_status = CASE \
           WHEN onboarding_status = 'aguardando_onboarding' THEN 'provisionado' \
           ELSE onboarding_status END, \
         updated_at = now() \
         WHERE id = $29",
    )
    .bind(&body.categoria)
    .bind(&body.whatsapp)
    .bind(&body.endereco)
    .bind(&body.logo_url)
    .bind(&body.cor_principal)
    .bind(&body.documento)
    .bind(&body.tipo_documento)
    .bind(body.vender_externamente)
    .bind(body.whatsapp_habilitado)
    .bind(&body.forma_pagamento)
    .bind(&body.plataforma_pagamento)
    .bind(&body.plataforma_credenciais)
    .bind(&body.nome_loja)
    .bind(&body.layout_style)
    .bind(&instagram)
    .bind(body.endereco_numero.as_deref().map(str::trim))
    .bind(body.vende_mais_18)
    .bind(&facebook)
    .bind(body.landing_headline.as_deref().map(str::trim))
    .bind(body.landing_sub.as_deref().map(str::trim))
    .bind(body.landing_badge.as_deref().map(str::trim))
    .bind(&body.cart_fab_style)
    .bind(body.cart_fab_animate)
    .bind(body.apenas_retirada)
    .bind(body.pagamento_na_retirada)
    .bind(body.entrega_somente_pix)
    .bind(body.pagamento_manual)
    .bind(body.landing_hero_image_url.as_ref().map(|s| s.trim().to_string()))
    .bind(&claims.sub)
    // Marcar "apenas retirada" nesta mesma edição zera as cortesias de
    // deslocamento (não há deslocamento pra ser cortesia). Se o campo não
    // veio na edição, COALESCE preserva o valor atual.
    .bind(match (body.apenas_retirada, body.coleta_gratis) {
        (Some(true), _) => Some(false),
        (_, v) => v,
    })
    .bind(match (body.apenas_retirada, body.entrega_reparado_gratis) {
        (Some(true), _) => Some(false),
        (_, v) => v,
    })
    .bind(&body.landing_highlights)
    .bind(&body.landing_texts)
    .bind(body.oferece_servicos)
    .bind(body.precisa_tela_cozinha)
    .bind(body.tem_motoboy_proprio)
    .bind(body.precisa_vendedor)
    .bind(body.atende_domicilio)
    .bind(&body.entrega_terceirizada_modo)
    .bind(body.tem_funcionarios)
    .bind(body.estilo_operacao.as_deref().map(normalize_estilo_operacao))
    .execute(&state.pool)
    .await?;

    // Desmarcou WhatsApp depois de ter habilitado → derruba a instância no motor.
    if body.whatsapp_habilitado == Some(false) && was_whatsapp_on {
        if let Err(e) = teardown_store_whatsapp(&state, &slug).await {
            tracing::warn!("teardown-whatsapp for slug {slug} failed (flag already saved): {e:?}");
        }
    }

    // Sync pickup_address (loja/vitrine/Assistente IA) when endereço ou
    // número foram tocados — lê o valor JÁ COALESCEado (endereco/numero
    // podem ter vindo só um dos dois nesta edição).
    if body.endereco.is_some() || body.endereco_numero.is_some() {
        let addr_row: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("SELECT endereco, endereco_numero FROM subscribers WHERE id = $1")
                .bind(&claims.sub)
                .fetch_optional(&state.pool)
                .await?;
        if let Some((endereco, numero)) = addr_row {
            let endereco = endereco.unwrap_or_default();
            if !endereco.trim().is_empty() {
                let pickup = match numero.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(n) => format!("{}, {}", endereco.trim(), n),
                    None => endereco.trim().to_string(),
                };
                if let Err(e) = sync_store_pickup_address(&state, &slug, &pickup).await {
                    tracing::warn!("sync-pickup-address for slug {slug} failed (endereco already saved): {e:?}");
                }
            }
        }
    }

    // Sync payment credentials when any payment field was touched.
    if body.forma_pagamento.is_some()
        || body.plataforma_pagamento.is_some()
        || body.plataforma_credenciais.is_some()
    {
        let row: Option<(String, Option<String>, Option<serde_json::Value>)> = sqlx::query_as(
            "SELECT forma_pagamento, plataforma_pagamento, plataforma_credenciais \
             FROM subscribers WHERE id = $1",
        )
        .bind(&claims.sub)
        .fetch_optional(&state.pool)
        .await?;
        if let Some((fp, pp, creds)) = row {
            if let Err(e) =
                sync_store_payment_credentials(&state, &slug, &fp, pp.as_deref(), creds.as_ref())
                    .await
            {
                tracing::warn!("sync-payment-credentials after edit failed: {e:?}");
            }
        }
    }

    // Necessidade operacional (checkboxes) libera motoboy/funcionários
    // independente do plano — ver sync_feature_flags. Sempre lê o valor
    // salvo (não o do body, que pode ter vindo parcial/None no PATCH).
    let flags_row: Option<(bool, bool, bool)> = sqlx::query_as(
        "SELECT tem_motoboy_proprio, precisa_vendedor, precisa_tela_cozinha FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    if let Some((tem_motoboy_proprio, precisa_vendedor, precisa_tela_cozinha)) = flags_row {
        if let Err(e) = sync_feature_flags(
            &state,
            &slug,
            tem_motoboy_proprio,
            precisa_vendedor || tem_motoboy_proprio || precisa_tela_cozinha,
        )
        .await
        {
            tracing::warn!("sync-feature-flags after edit failed: {e:?}");
        }
        // Só faz sentido escolher Uber Direct automático vs motoboy/99pop
        // manual pra quem entrega e não tem motoboy próprio (quem tem
        // motoboy já cai na fila dele; quem só retira não tem entrega
        // terceirizada nenhuma).
        if body.entrega_terceirizada_modo.is_some() && !tem_motoboy_proprio {
            if let Err(e) =
                sync_delivery_preference(&state, &slug, body.entrega_terceirizada_modo.as_deref())
                    .await
            {
                tracing::warn!("sync-delivery-preference after edit failed: {e:?}");
            }
        }
    }

    Ok(Json(serde_json::json!({ "updated": true })))
}

pub(crate) async fn sync_store_payment_credentials(
    state: &AppState,
    slug: &str,
    forma_pagamento: &str,
    plataforma_pagamento: Option<&str>,
    plataforma_credenciais: Option<&serde_json::Value>,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let url = format!(
        "{}/internal/sync-payment-credentials",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "forma_pagamento": forma_pagamento,
            "plataforma_pagamento": plataforma_pagamento,
            "plataforma_credenciais": plataforma_credenciais,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-payment-credentials unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "sync-payment-credentials failed: {status} {text}"
        )));
    }
    Ok(())
}

/// Espelho de `sync_store_payment_credentials` — libera as features
/// "motoboy"/"funcionarios" no ecommerce-api (override em `feature_flags`,
/// independente do plano) sempre que a loja marca precisar de motoboy
/// próprio, vendedor ou tela de cozinha em /meu-plano.
pub(crate) async fn sync_feature_flags(
    state: &AppState,
    slug: &str,
    needs_motoboy: bool,
    needs_funcionarios: bool,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let url = format!(
        "{}/internal/sync-feature-flags",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "needs_motoboy": needs_motoboy,
            "needs_funcionarios": needs_funcionarios,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-feature-flags unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("sync-feature-flags failed: {status} {text}")));
    }
    Ok(())
}

/// Espelho de `sync_feature_flags` — reflete a escolha de /meu-plano ("uso
/// Uber Direct automático" vs "eu mesmo chamo motoboy/99pop manual") em
/// `tenant_delivery_settings` no ecommerce-api, ligando junto a feature
/// `entrega_terceirizada` (senão a tela de admin da loja continuaria 403
/// mesmo depois do lojista escolher o modo aqui).
pub(crate) async fn sync_delivery_preference(
    state: &AppState,
    slug: &str,
    modo: Option<&str>,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let Some(modo) = modo else { return Ok(()) };
    let (mode, primary_provider) = match modo {
        "automatico" => ("automatico", Some("uber_direct")),
        _ => ("manual", None),
    };
    let url = format!(
        "{}/internal/sync-delivery-settings",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "mode": mode,
            "primary_provider": primary_provider,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-delivery-settings unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "sync-delivery-settings failed: {status} {text}"
        )));
    }
    Ok(())
}

/// Espelho de `sync_store_payment_credentials` — chamado quando o lojista
/// edita endereço/número em /meu-plano/layout, pra manter
/// `ecommerce.tenants.pickup_address` (vitrine + tool de localização do
/// Assistente IA) em dia com o que está salvo aqui.
pub(crate) async fn sync_store_pickup_address(
    state: &AppState,
    slug: &str,
    pickup_address: &str,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let url = format!(
        "{}/internal/sync-pickup-address",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "pickup_address": pickup_address,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-pickup-address unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("sync-pickup-address failed: {status} {text}")));
    }
    Ok(())
}

async fn teardown_store_whatsapp(state: &AppState, slug: &str) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let url = format!(
        "{}/internal/teardown-whatsapp",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({ "tenant_slug": slug }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("teardown-whatsapp unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "teardown-whatsapp failed: {status} {text}"
        )));
    }
    Ok(())
}

/// Push the lojista's platform Argon2 hash to ecommerce admin for a tenant.
/// Creates the admin row if missing (same email). Used by Trocar senha and
/// any future password path so `/loja/admin/login` always matches platform.
pub async fn sync_ecommerce_admin_password(
    state: &AppState,
    slug: &str,
    admin_email: &str,
    admin_password_hash: &str,
    admin_name: Option<&str>,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal(
            "ECOMMERCE_INTERNAL_URL/ECOMMERCE_INTERNAL_KEY not configured — não dá pra sincronizar a senha da loja".to_string(),
        ));
    }
    let url = format!(
        "{}/internal/sync-admin-password",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let mut body = serde_json::json!({
        "tenant_slug": slug,
        "admin_email": admin_email,
        "admin_password_hash": admin_password_hash,
    });
    if let Some(name) = admin_name.map(str::trim).filter(|s| !s.is_empty()) {
        body["admin_name"] = serde_json::json!(name);
    }
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-admin-password unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        tracing::error!("sync-admin-password failed: {status} {text}");
        return Err(AppError::Internal(format!(
            "não foi possível sincronizar a senha do painel da loja (status {status})"
        )));
    }
    Ok(())
}

/// Sync ecommerce tenant + subscription status without deleting store data.
/// Maps Servitrine subscriber status → ecommerce tenant status:
/// - `ativo` → `ativo`
/// - `pausado` / `pendente` / `inadimplente` / `suspenso` → `suspenso`
/// - `cancelado` / `sem_assinatura` → `cancelado`
/// Never deletes store data.
/// Optional `plan_code` updates the ecommerce subscription plan (upgrade path).
pub async fn sync_ecommerce_tenant_status(
    state: &AppState,
    slug: &str,
    subscriber_status: &str,
) -> Result<(), AppError> {
    sync_ecommerce_tenant_status_with_plan(state, slug, subscriber_status, None).await
}

pub async fn sync_ecommerce_tenant_status_with_plan(
    state: &AppState,
    slug: &str,
    subscriber_status: &str,
    plan_code: Option<&str>,
) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        tracing::warn!(
            "sync ecommerce tenant status skipped (ECOMMERCE_INTERNAL_URL/KEY unset) slug={slug} status={subscriber_status}"
        );
        return Ok(());
    }
    let tenant_status = match subscriber_status {
        "ativo" => "ativo",
        "pausado" | "pendente" | "inadimplente" | "suspenso" => "suspenso",
        "cancelado" | "sem_assinatura" => "cancelado",
        _ => {
            tracing::warn!(
                "sync ecommerce tenant status: unknown subscriber status {subscriber_status:?} for {slug}"
            );
            return Ok(());
        }
    };
    let url = format!(
        "{}/internal/set-tenant-status",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let mut body = serde_json::json!({
        "tenant_slug": slug,
        "status": tenant_status,
    });
    if let Some(plan) = plan_code.map(str::trim).filter(|s| !s.is_empty()) {
        body["plan_code"] = serde_json::json!(plan);
    }
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("set-tenant-status unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        // Soft: provision may not exist yet; cancel still succeeds locally.
        if status.as_u16() == 404 {
            tracing::warn!("set-tenant-status: tenant slug {slug} not found yet");
            return Ok(());
        }
        return Err(AppError::Internal(format!(
            "set-tenant-status failed: {status} {text}"
        )));
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct TenantConfigResponse {
    pub slug: String,
    pub loja_nome: String,
    pub plano: String,
    pub vender_externamente: bool,
    pub whatsapp_habilitado: bool,
    /// Número de contato da loja (só dígitos) pra `https://wa.me/{whatsapp}`
    /// na vitrine — nunca credenciais de pagamento.
    pub whatsapp: String,
    pub forma_pagamento: String,
    pub plataforma_pagamento: Option<String>,
    /// True só quando a conexão veio do fluxo OAuth novo — uma conexão do
    /// modelo antigo (Access Token colado manualmente, antes desta feature)
    /// tem `forma_pagamento = 'plataforma'` mas isso aqui fica false, pra
    /// o painel do lojista (AdminLayout.tsx) saber que precisa reconectar
    /// de verdade antes de liberar o painel.
    pub plataforma_oauth: bool,
    pub layout_style: String,
    /// "ecommerce" ou "eletronicos" — a vitrine usa isso pra evitar copy
    /// padrão de comida/delivery (as 3 temas de layout hoje são todos
    /// voltados pra food-delivery) num negócio de outro ramo.
    pub vertical: String,
    pub cor_principal: Option<String>,
    /// Checkout deve exigir consentimento mais18 além da compra normal.
    pub vende_mais_18: bool,
    /// Vitrine: só retirada no local (sem entrega).
    pub apenas_retirada: bool,
    /// Ramo eletrônica: coleta do aparelho a reparar é cortesia.
    pub coleta_gratis: bool,
    /// Ramo eletrônica: entrega do aparelho reparado é cortesia.
    pub entrega_reparado_gratis: bool,
    /// Pagamento de pedidos de retirada só no ato da retirada.
    pub pagamento_na_retirada: bool,
    /// Entrega só com Pix já pago no checkout.
    pub entrega_somente_pix: bool,
    /// Preferência: confirmação manual (sem QR Pix online).
    pub pagamento_manual: bool,
    pub endereco: Option<String>,
    pub endereco_numero: Option<String>,
    pub instagram: Option<String>,
    pub facebook: Option<String>,
    pub logo_url: Option<String>,
    pub landing_headline: Option<String>,
    pub landing_sub: Option<String>,
    pub landing_badge: Option<String>,
    pub landing_highlights: Option<serde_json::Value>,
    pub landing_texts: Option<serde_json::Value>,
    pub oferece_servicos: bool,
    pub precisa_tela_cozinha: bool,
    pub tem_motoboy_proprio: bool,
    pub precisa_vendedor: bool,
    /// Guarda-chuva (migration 0039) — o admin da loja só mostra a seção de
    /// preferências de funcionário quando isto é true, e usa `estilo_operacao`
    /// pra decidir rótulo (garçom x vendedor) e o que aparece.
    pub tem_funcionarios: bool,
    /// "restaurante" | "loja".
    pub estilo_operacao: String,
    pub landing_hero_image_url: Option<String>,
    pub cart_fab_style: String,
    pub cart_fab_animate: bool,
    pub atende_domicilio: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct TenantConfigRow {
    loja_nome: String,
    plan_code: String,
    vender_externamente: bool,
    whatsapp_habilitado: bool,
    whatsapp: String,
    forma_pagamento: String,
    plataforma_pagamento: Option<String>,
    plataforma_oauth: bool,
    layout_style: String,
    vertical: String,
    cor_principal: Option<String>,
    vende_mais_18: bool,
    apenas_retirada: bool,
    coleta_gratis: bool,
    entrega_reparado_gratis: bool,
    pagamento_na_retirada: bool,
    entrega_somente_pix: bool,
    pagamento_manual: bool,
    endereco: Option<String>,
    endereco_numero: Option<String>,
    instagram: Option<String>,
    facebook: Option<String>,
    logo_url: Option<String>,
    landing_headline: Option<String>,
    landing_sub: Option<String>,
    landing_badge: Option<String>,
    landing_highlights: Option<serde_json::Value>,
    landing_texts: Option<serde_json::Value>,
    oferece_servicos: bool,
    precisa_tela_cozinha: bool,
    tem_motoboy_proprio: bool,
    precisa_vendedor: bool,
    tem_funcionarios: bool,
    estilo_operacao: String,
    landing_hero_image_url: Option<String>,
    cart_fab_style: String,
    cart_fab_animate: bool,
    atende_domicilio: bool,
}

/// Endpoint PÚBLICO (sem auth) que o motor de e-commerce (ecommerce/
/// frontend) consulta pra saber como aplicar o gating condicional do
/// onboarding daquele tenant — Pedidos, seção de WhatsApp em
/// Configurações, toggle de confirmar recebimento manual. Só devolve as
/// FLAGS + WhatsApp de contato da loja, nunca `plataforma_credenciais`
/// (isso fica só no /api/me autenticado do próprio assinante, nunca sai daqui).
pub async fn tenant_config(
    State(state): State<AppState>,
    axum::extract::Path(slug): axum::extract::Path<String>,
) -> Result<Json<TenantConfigResponse>, AppError> {
    let row: Option<TenantConfigRow> = sqlx::query_as(
        "SELECT loja_nome, plan_code, vender_externamente, whatsapp_habilitado, whatsapp, \
         forma_pagamento, plataforma_pagamento, \
         COALESCE(plataforma_credenciais->>'source' = 'oauth', false) as plataforma_oauth, \
         COALESCE(layout_style, 'ufersin') as layout_style, vertical, cor_principal, \
         COALESCE(vende_mais_18, false) as vende_mais_18, \
         COALESCE(apenas_retirada, false) as apenas_retirada, \
         COALESCE(coleta_gratis, false) as coleta_gratis, \
         COALESCE(entrega_reparado_gratis, false) as entrega_reparado_gratis, \
         COALESCE(pagamento_na_retirada, false) as pagamento_na_retirada, \
         COALESCE(entrega_somente_pix, false) as entrega_somente_pix, \
         COALESCE(pagamento_manual, false) as pagamento_manual, \
         endereco, endereco_numero, instagram, facebook, logo_url, \
         landing_headline, landing_sub, landing_badge, landing_highlights, landing_texts, \
         COALESCE(oferece_servicos, false) as oferece_servicos, \
         COALESCE(precisa_tela_cozinha, false) as precisa_tela_cozinha, \
         COALESCE(tem_motoboy_proprio, false) as tem_motoboy_proprio, \
         COALESCE(precisa_vendedor, false) as precisa_vendedor,          COALESCE(tem_funcionarios, false) as tem_funcionarios,          COALESCE(estilo_operacao, 'loja') as estilo_operacao, landing_hero_image_url, \
         COALESCE(cart_fab_style, 'sacola') as cart_fab_style, \
         COALESCE(cart_fab_animate, false) as cart_fab_animate, \
         COALESCE(atende_domicilio, false) as atende_domicilio \
         FROM subscribers WHERE slug = $1 AND status = 'ativo'",
    )
    .bind(&slug)
    .fetch_optional(&state.pool)
    .await?;
    let row = row.ok_or_else(|| AppError::NotFound("loja não encontrada".to_string()))?;

    let whatsapp: String = row.whatsapp.chars().filter(|c| c.is_ascii_digit()).collect();

    Ok(Json(TenantConfigResponse {
        slug,
        loja_nome: row.loja_nome,
        plano: row.plan_code,
        vender_externamente: row.vender_externamente,
        whatsapp_habilitado: row.whatsapp_habilitado,
        whatsapp,
        forma_pagamento: row.forma_pagamento,
        plataforma_pagamento: row.plataforma_pagamento,
        plataforma_oauth: row.plataforma_oauth,
        layout_style: match row.layout_style.as_str() {
            "burgerbite" | "burgerhouse" | "editorial" | "ufersin" => row.layout_style,
            _ => "ufersin".to_string(),
        },
        vertical: row.vertical,
        cor_principal: row.cor_principal,
        vende_mais_18: row.vende_mais_18,
        apenas_retirada: row.apenas_retirada,
        // Loja sem deslocamento nenhum não tem "grátis" a oferecer — força
        // false na leitura também, pra um dado legado inconsistente no banco
        // nunca fazer o vrtech oferecer coleta/entrega numa loja de retirada.
        coleta_gratis: !row.apenas_retirada && row.coleta_gratis,
        entrega_reparado_gratis: !row.apenas_retirada && row.entrega_reparado_gratis,
        pagamento_na_retirada: row.pagamento_na_retirada,
        entrega_somente_pix: row.entrega_somente_pix,
        pagamento_manual: row.pagamento_manual,
        endereco: row.endereco,
        endereco_numero: row.endereco_numero,
        instagram: row.instagram,
        facebook: row.facebook,
        logo_url: row.logo_url,
        landing_headline: row.landing_headline,
        landing_sub: row.landing_sub,
        landing_badge: row.landing_badge,
        landing_highlights: row.landing_highlights,
        landing_texts: row.landing_texts,
        oferece_servicos: row.oferece_servicos,
        precisa_tela_cozinha: row.precisa_tela_cozinha,
        tem_motoboy_proprio: row.tem_motoboy_proprio,
        precisa_vendedor: row.precisa_vendedor,
        tem_funcionarios: row.tem_funcionarios,
        estilo_operacao: row.estilo_operacao,
        landing_hero_image_url: row.landing_hero_image_url,
        cart_fab_style: match row.cart_fab_style.as_str() {
            "cart_icon" => "cart_icon".to_string(),
            _ => "sacola".to_string(),
        },
        cart_fab_animate: row.cart_fab_animate,
        atende_domicilio: row.oferece_servicos && row.atende_domicilio,
    }))
}

// ---------- Meu Plano -> Financeiro -> Fiscal ----------
//
// Endpoint isolado (não empilhado no PATCH gigante de editar_onboarding
// acima) porque os campos aqui são de um domínio bem separado (dados
// fiscais da empresa) e o UPDATE dedicado é mais fácil de auditar do que
// mais um bind posicional no meio de uma query com ~40 campos já.

/// 27 UFs -- lista fixa, não precisa de tabela (nunca muda). Usada pelo
/// dropdown de UF em vez do `<input maxLength={2}>` livre que existia.
const BRAZIL_STATES: [(&str, &str); 27] = [
    ("AC", "Acre"), ("AL", "Alagoas"), ("AP", "Amapá"), ("AM", "Amazonas"),
    ("BA", "Bahia"), ("CE", "Ceará"), ("DF", "Distrito Federal"), ("ES", "Espírito Santo"),
    ("GO", "Goiás"), ("MA", "Maranhão"), ("MT", "Mato Grosso"), ("MS", "Mato Grosso do Sul"),
    ("MG", "Minas Gerais"), ("PA", "Pará"), ("PB", "Paraíba"), ("PR", "Paraná"),
    ("PE", "Pernambuco"), ("PI", "Piauí"), ("RJ", "Rio de Janeiro"), ("RN", "Rio Grande do Norte"),
    ("RS", "Rio Grande do Sul"), ("RO", "Rondônia"), ("RR", "Roraima"), ("SC", "Santa Catarina"),
    ("SP", "São Paulo"), ("SE", "Sergipe"), ("TO", "Tocantins"),
];

#[derive(Debug, Serialize)]
pub struct StateOption {
    pub uf: &'static str,
    pub nome: &'static str,
}

pub async fn list_states() -> Json<Vec<StateOption>> {
    Json(BRAZIL_STATES.iter().map(|(uf, nome)| StateOption { uf, nome }).collect())
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CityOption {
    pub codigo_ibge: String,
    pub nome: String,
}

/// Município depende da UF -- só carrega depois que o front sabe a UF,
/// nunca os ~5.570 municípios do Brasil de uma vez (seção 53 do pedido).
pub async fn list_cities_by_state(
    State(state): State<AppState>,
    Path(uf): Path<String>,
) -> Result<Json<Vec<CityOption>>, AppError> {
    let uf = uf.trim().to_uppercase();
    if !BRAZIL_STATES.iter().any(|(code, _)| *code == uf) {
        return Err(AppError::BadRequest("UF inválida".to_string()));
    }
    let cities: Vec<CityOption> = sqlx::query_as(
        "SELECT codigo_ibge, nome FROM municipios_ibge WHERE uf = $1 ORDER BY nome",
    )
    .bind(&uf)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(cities))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FiscalConfigInput {
    pub cnpj: String,
    pub razao_social: String,
    #[serde(default)]
    pub nome_fantasia: Option<String>,
    #[serde(default)]
    pub inscricao_estadual: Option<String>,
    pub logradouro: String,
    pub numero: String,
    #[serde(default)]
    pub complemento: Option<String>,
    pub bairro: String,
    pub municipio: String,
    /// Código oficial IBGE do município escolhido no dropdown (FK pra
    /// `municipios_ibge`) -- o nome sozinho (`municipio` acima, mantido só
    /// pro payload que já vai pro Jubilados) não basta pro documento fiscal.
    pub municipio_codigo_ibge: String,
    pub uf: String,
    pub cep: String,
    /// "simples_nacional" | "lucro_presumido" | "lucro_real" — mesma
    /// nomenclatura usada em Empresa.RegimeTributario do Jubilados.
    pub regime_tributario: String,
    /// CRT (Código de Regime Tributário do Jubilados): 1=Simples Nacional,
    /// 2=Simples excesso sublimite, 3=Regime Normal.
    pub crt: i32,
    pub ambiente: String,
}

#[derive(Debug, Serialize)]
pub struct FiscalConfigOutput {
    pub jubilados_empresa_id: String,
}

#[derive(Debug, Serialize)]
pub struct FiscalConfigWithStatus {
    #[serde(flatten)]
    pub config: FiscalConfigInput,
    pub jubilados_empresa_id: String,
}

/// Estado atual salvo (se houver) -- sem isso, reabrir a tela de fiscal
/// sempre parecia "em branco" mesmo pra quem já tinha cadastrado a empresa
/// antes, e a seção de certificado (que só faz sentido depois da empresa
/// existir no Jubilados) nunca aparecia de novo depois de um F5.
pub async fn get_fiscal_config(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<Option<FiscalConfigWithStatus>>, AppError> {
    let row: Option<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i32>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT fiscal_cnpj, fiscal_razao_social, fiscal_nome_fantasia, fiscal_inscricao_estadual, \
                fiscal_logradouro, fiscal_numero, fiscal_complemento, fiscal_bairro, fiscal_municipio, \
                fiscal_municipio_codigo_ibge, fiscal_uf, fiscal_cep, fiscal_regime_tributario, fiscal_crt, \
                fiscal_ambiente, jubilados_empresa_id::text \
         FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let Some((
        cnpj,
        razao_social,
        nome_fantasia,
        inscricao_estadual,
        logradouro,
        numero,
        complemento,
        bairro,
        municipio,
        municipio_codigo_ibge,
        uf,
        cep,
        regime_tributario,
        crt,
        ambiente,
        jubilados_empresa_id,
    )) = row
    else {
        return Ok(Json(None));
    };
    // Sem CNPJ salvo ainda = nunca configurou -- devolve None pro front
    // saber que é a primeira vez (nunca mostra formulário "quase certo"
    // com metade dos campos vazios sem o usuário perceber).
    let Some(cnpj) = cnpj.filter(|s| !s.trim().is_empty()) else {
        return Ok(Json(None));
    };
    let Some(jubilados_empresa_id) = jubilados_empresa_id else {
        return Ok(Json(None));
    };
    Ok(Json(Some(FiscalConfigWithStatus {
        config: FiscalConfigInput {
            cnpj,
            razao_social: razao_social.unwrap_or_default(),
            nome_fantasia,
            inscricao_estadual,
            logradouro: logradouro.unwrap_or_default(),
            numero: numero.unwrap_or_default(),
            complemento,
            bairro: bairro.unwrap_or_default(),
            municipio: municipio.unwrap_or_default(),
            municipio_codigo_ibge: municipio_codigo_ibge.unwrap_or_default(),
            uf: uf.unwrap_or_default(),
            cep: cep.unwrap_or_default(),
            regime_tributario: regime_tributario.unwrap_or_else(|| "simples_nacional".to_string()),
            crt: crt.unwrap_or(1),
            ambiente: ambiente.unwrap_or_else(|| "homologacao".to_string()),
        },
        jubilados_empresa_id,
    })))
}

pub async fn salvar_fiscal_config(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<FiscalConfigInput>,
) -> Result<Json<FiscalConfigOutput>, AppError> {
    if !matches!(body.ambiente.as_str(), "homologacao" | "producao") {
        return Err(AppError::BadRequest("ambiente deve ser 'homologacao' ou 'producao'".to_string()));
    }
    if !matches!(body.regime_tributario.as_str(), "simples_nacional" | "lucro_presumido" | "lucro_real") {
        return Err(AppError::BadRequest(
            "regime_tributario deve ser 'simples_nacional', 'lucro_presumido' ou 'lucro_real'".to_string(),
        ));
    }
    let uf_upper = body.uf.trim().to_uppercase();
    if !BRAZIL_STATES.iter().any(|(code, _)| *code == uf_upper) {
        return Err(AppError::BadRequest("UF inválida".to_string()));
    }
    // Município tem que pertencer à UF escolhida -- nunca aceita um código
    // IBGE de outro estado deixado pra trás depois de trocar a UF no front.
    let municipio_valido: Option<(String,)> = sqlx::query_as(
        "SELECT nome FROM municipios_ibge WHERE codigo_ibge = $1 AND uf = $2",
    )
    .bind(&body.municipio_codigo_ibge)
    .bind(&uf_upper)
    .fetch_optional(&state.pool)
    .await?;
    if municipio_valido.is_none() {
        return Err(AppError::BadRequest(
            "município inválido para a UF selecionada".to_string(),
        ));
    }
    if state.jubilados_api_url.is_empty() || state.jubilados_internal_key.is_empty() {
        return Err(AppError::Internal(
            "módulo fiscal não configurado neste ambiente (JUBILADOS_API_URL/JUBILADOS_INTERNAL_KEY)".to_string(),
        ));
    }

    let row: Option<(Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT slug, status, jubilados_empresa_id::text FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (slug_opt, status, existing_empresa_id) =
        row.ok_or_else(|| AppError::NotFound("assinante não encontrado".to_string()))?;
    let slug = slug_opt.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("").to_string();
    if slug.is_empty() {
        return Err(AppError::BadRequest(
            "conclua o cadastro da loja em /onboarding antes de configurar o fiscal".to_string(),
        ));
    }
    if status != "ativo" {
        return Err(AppError::BadRequest("assinatura não está ativa".to_string()));
    }

    let empresa_id = upsert_jubilados_empresa(&state, existing_empresa_id.as_deref(), &body).await?;

    sqlx::query(
        "UPDATE subscribers SET jubilados_empresa_id = $1::uuid, fiscal_cnpj = $2, fiscal_razao_social = $3, \
           fiscal_nome_fantasia = $4, fiscal_inscricao_estadual = $5, fiscal_logradouro = $6, fiscal_numero = $7, \
           fiscal_complemento = $8, fiscal_bairro = $9, fiscal_municipio = $10, fiscal_uf = $11, fiscal_cep = $12, \
           fiscal_regime_tributario = $13, fiscal_crt = $14, fiscal_ambiente = $15, \
           fiscal_municipio_codigo_ibge = $16, updated_at = now() \
         WHERE id = $17",
    )
    .bind(&empresa_id)
    .bind(&body.cnpj)
    .bind(&body.razao_social)
    .bind(&body.nome_fantasia)
    .bind(&body.inscricao_estadual)
    .bind(&body.logradouro)
    .bind(&body.numero)
    .bind(&body.complemento)
    .bind(&body.bairro)
    .bind(&body.municipio)
    .bind(&uf_upper)
    .bind(&body.cep)
    .bind(&body.regime_tributario)
    .bind(body.crt)
    .bind(&body.ambiente)
    .bind(&body.municipio_codigo_ibge)
    .bind(&claims.sub)
    .execute(&state.pool)
    .await?;

    sync_fiscal_config(&state, &slug, &empresa_id, &body.ambiente).await?;

    Ok(Json(FiscalConfigOutput { jubilados_empresa_id: empresa_id }))
}

/// Cria a Empresa no Jubilados (POST) na primeira vez, ou atualiza (PUT) se
/// já existe um `jubilados_empresa_id` salvo -- nunca duplica.
async fn upsert_jubilados_empresa(
    state: &AppState,
    existing_empresa_id: Option<&str>,
    body: &FiscalConfigInput,
) -> Result<String, AppError> {
    let payload = serde_json::json!({
        "cnpj": body.cnpj,
        "razaoSocial": body.razao_social,
        "nomeFantasia": body.nome_fantasia,
        "inscricaoEstadual": body.inscricao_estadual,
        "logradouro": body.logradouro,
        "numero": body.numero,
        "complemento": body.complemento,
        "bairro": body.bairro,
        "municipio": body.municipio,
        "uf": body.uf,
        "cep": body.cep,
        "regimeTributario": body.regime_tributario,
        "crt": body.crt,
    });
    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = if let Some(id) = existing_empresa_id {
        state
            .http
            .put(format!("{base}/api/empresa/{id}"))
            .header("x-internal-key", state.jubilados_internal_key.as_str())
            .json(&payload)
            .send()
            .await
    } else {
        state
            .http
            .post(format!("{base}/api/empresa"))
            .header("x-internal-key", state.jubilados_internal_key.as_str())
            .json(&payload)
            .send()
            .await
    }
    .map_err(|e| AppError::Internal(format!("jubilados empresa request failed: {e}")))?;

    // Empresa já existe no Jubilados com este CNPJ (cenário real: tentativa
    // anterior criou lá mas falhou antes de persistir o id aqui) -- busca
    // pelo CNPJ em vez de travar num 409 pra sempre.
    if resp.status() == reqwest::StatusCode::CONFLICT && existing_empresa_id.is_none() {
        return find_jubilados_empresa_by_cnpj(state, &body.cnpj).await;
    }

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("jubilados empresa failed: {status} {text}")));
    }
    #[derive(Deserialize)]
    struct EmpresaIdResponse {
        id: uuid::Uuid,
    }
    let parsed: EmpresaIdResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa parse failed: {e}")))?;
    Ok(parsed.id.to_string())
}

/// Não existe endpoint de busca por CNPJ no Jubilados -- só listar e
/// filtrar (confirmado lendo `EmpresaController.ListarAsync`, que devolve
/// CNPJ de toda empresa). Usado só como recuperação do cenário acima.
async fn find_jubilados_empresa_by_cnpj(state: &AppState, cnpj: &str) -> Result<String, AppError> {
    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = state
        .http
        .get(format!("{base}/api/empresa"))
        .header("x-internal-key", state.jubilados_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa list failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Internal("jubilados empresa list failed".to_string()));
    }
    #[derive(Deserialize)]
    struct EmpresaListItem {
        id: uuid::Uuid,
        cnpj: String,
    }
    let list: Vec<EmpresaListItem> = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa list parse failed: {e}")))?;
    let digits: String = cnpj.chars().filter(char::is_ascii_digit).collect();
    list.into_iter()
        .find(|e| e.cnpj.chars().filter(char::is_ascii_digit).collect::<String>() == digits)
        .map(|e| e.id.to_string())
        .ok_or_else(|| AppError::Internal("empresa com este CNPJ não encontrada no Jubilados".to_string()))
}

#[derive(Debug, Serialize)]
pub struct CertificadoStatus {
    pub valido: bool,
    pub titular: Option<String>,
    pub validade: Option<chrono::DateTime<chrono::Utc>>,
    pub dias_restantes: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EmpresaCertificadoInfo {
    #[serde(rename = "certificadoValidade")]
    certificado_validade: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(rename = "certificadoSalvo")]
    certificado_salvo: bool,
    /// Mesma resposta `GET /api/empresa/{id}` já traz isso -- reaproveitado
    /// aqui pra também expor o status do CSC sem round-trip extra.
    #[serde(rename = "cscSalvo", default)]
    csc_salvo: bool,
}

#[derive(Debug, Serialize)]
pub struct CscStatus {
    pub salvo: bool,
}

#[derive(Debug, Deserialize)]
pub struct CscInput {
    pub csc_id: String,
    pub csc_token: String,
}

/// CSC (Código de Segurança do Contribuinte) — só exigido pra NFC-e (venda
/// de balcão pro consumidor final), diferente do certificado (exigido pra
/// qualquer emissão). É único por empresa/UF, gerado pelo próprio lojista
/// no portal da SEFAZ do seu estado (nunca um valor genérico/compartilhado
/// — cada CNPJ tem o seu). Mesmo contrato do certificado: nunca fica salvo
/// aqui, só repassado pro Jubilados.
pub async fn salvar_csc(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<CscInput>,
) -> Result<Json<CscStatus>, AppError> {
    if state.jubilados_api_url.is_empty() || state.jubilados_internal_key.is_empty() {
        return Err(AppError::Internal(
            "módulo fiscal não configurado neste ambiente (JUBILADOS_API_URL/JUBILADOS_INTERNAL_KEY)".to_string(),
        ));
    }
    let empresa_id: Option<(String,)> = sqlx::query_as(
        "SELECT jubilados_empresa_id::text FROM subscribers WHERE id = $1 AND jubilados_empresa_id IS NOT NULL",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (empresa_id,) = empresa_id
        .ok_or_else(|| AppError::BadRequest("salve os dados fiscais da empresa antes de enviar o CSC".to_string()))?;

    if body.csc_id.trim().is_empty() || body.csc_token.trim().is_empty() {
        return Err(AppError::BadRequest("CSC ID e CSC Token são obrigatórios".to_string()));
    }

    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = state
        .http
        .put(format!("{base}/api/empresa/{empresa_id}/csc"))
        .header("x-internal-key", state.jubilados_internal_key.as_str())
        .json(&serde_json::json!({
            "cscId": body.csc_id.trim(),
            "cscToken": body.csc_token.trim(),
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados csc request failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        return Err(AppError::Internal(format!("jubilados recusou o CSC: {status}")));
    }
    Ok(Json(CscStatus { salvo: true }))
}

/// Espelha `get_certificado_status`, só que pro CSC.
pub async fn get_csc_status(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<CscStatus>, AppError> {
    let row: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT jubilados_empresa_id::text FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let Some(empresa_id) = row.and_then(|(id,)| id) else {
        return Ok(Json(CscStatus { salvo: false }));
    };
    if state.jubilados_api_url.is_empty() || state.jubilados_internal_key.is_empty() {
        return Err(AppError::Internal("módulo fiscal não configurado neste ambiente".to_string()));
    }
    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = state
        .http
        .get(format!("{base}/api/empresa/{empresa_id}"))
        .header("x-internal-key", state.jubilados_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa request failed: {e}")))?;
    if !resp.status().is_success() {
        return Ok(Json(CscStatus { salvo: false }));
    }
    let parsed: EmpresaCertificadoInfo = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa parse failed: {e}")))?;
    Ok(Json(CscStatus { salvo: parsed.csc_salvo }))
}

/// Consulta se a empresa já tem certificado salvo no Jubilados sem precisar
/// reenviar nada -- cobre o caso de linkar uma empresa já existente (mesmo
/// CNPJ, ver `upsert_jubilados_empresa`) que já tinha certificado
/// configurado antes. `GET /api/empresa/{id}` do Jubilados nunca devolve o
/// certificado/senha em si, só um booleano (`certificadoSalvo`) -- seguro
/// expor aqui.
pub async fn get_certificado_status(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<Option<CertificadoStatus>>, AppError> {
    let row: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT jubilados_empresa_id::text FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let Some(empresa_id) = row.and_then(|(id,)| id) else {
        return Ok(Json(None));
    };
    if state.jubilados_api_url.is_empty() || state.jubilados_internal_key.is_empty() {
        return Err(AppError::Internal("módulo fiscal não configurado neste ambiente".to_string()));
    }
    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = state
        .http
        .get(format!("{base}/api/empresa/{empresa_id}"))
        .header("x-internal-key", state.jubilados_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa request failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("jubilados empresa {empresa_id} respondeu {status}: {text}")));
    }
    let parsed: EmpresaCertificadoInfo = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados empresa parse failed: {e}")))?;
    if !parsed.certificado_salvo {
        return Ok(Json(None));
    }
    let dias_restantes = parsed
        .certificado_validade
        .map(|v| (v - chrono::Utc::now()).num_days());
    Ok(Json(Some(CertificadoStatus {
        valido: true,
        titular: None,
        validade: parsed.certificado_validade,
        dias_restantes,
    })))
}

/// Upload do certificado digital A1 (.pfx/.p12). NUNCA persiste o
/// certificado nem a senha no nosso banco -- abre localmente só pra
/// validar (senha certa? ainda válido?), extrai titular/validade, e
/// repassa direto pro Jubilados (`PUT /api/empresa/{id}/certificado`, que
/// é quem de fato guarda e usa isso pra assinar XML). Nunca loga, nunca
/// devolve o certificado/senha na resposta.
pub async fn upload_certificado(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    mut multipart: axum::extract::Multipart,
) -> Result<Json<CertificadoStatus>, AppError> {
    if state.jubilados_api_url.is_empty() || state.jubilados_internal_key.is_empty() {
        return Err(AppError::Internal(
            "módulo fiscal não configurado neste ambiente (JUBILADOS_API_URL/JUBILADOS_INTERNAL_KEY)".to_string(),
        ));
    }

    let empresa_id: Option<(String,)> = sqlx::query_as(
        "SELECT jubilados_empresa_id::text FROM subscribers WHERE id = $1 AND jubilados_empresa_id IS NOT NULL",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (empresa_id,) = empresa_id.ok_or_else(|| {
        AppError::BadRequest("salve os dados fiscais da empresa antes de enviar o certificado".to_string())
    })?;

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut senha: Option<String> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("upload inválido: {e}")))?
    {
        match field.name() {
            Some("certificado") => {
                file_bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("falha ao ler o arquivo: {e}")))?
                        .to_vec(),
                );
            }
            Some("senha") => {
                senha = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("falha ao ler a senha: {e}")))?,
                );
            }
            _ => {}
        }
    }
    let file_bytes = file_bytes.ok_or_else(|| AppError::BadRequest("arquivo do certificado ausente".to_string()))?;
    let senha = senha.ok_or_else(|| AppError::BadRequest("senha do certificado ausente".to_string()))?;

    // Abre o PKCS#12 com a senha informada -- rejeita aqui mesmo (nunca
    // manda pro Jubilados) se a senha estiver errada ou o arquivo não for
    // um certificado válido. Usa `openssl` (libssl de verdade) em vez da
    // crate `p12`, que não decodifica o PBES2/AES-256-CBC usado por
    // certificados exportados com ferramentas atuais.
    let pkcs12 = openssl::pkcs12::Pkcs12::from_der(&file_bytes)
        .map_err(|_| AppError::BadRequest("arquivo não é um certificado .pfx/.p12 válido".to_string()))?;
    let parsed = pkcs12
        .parse2(&senha)
        .map_err(|_| AppError::BadRequest("senha do certificado incorreta".to_string()))?;
    let cert = parsed
        .cert
        .ok_or_else(|| AppError::BadRequest("certificado não contém nenhum certificado X.509".to_string()))?;

    let titular = cert
        .subject_name()
        .entries_by_nid(openssl::nid::Nid::COMMONNAME)
        .next()
        .and_then(|e| e.data().as_utf8().ok())
        .map(|s| s.to_string());
    // Asn1Time não converte direto pra chrono -- formata e reparsa (padrão
    // usual com a crate openssl, que não expõe isso de outro jeito).
    let not_after_str = cert.not_after().to_string();
    let validade = chrono::NaiveDateTime::parse_from_str(&not_after_str, "%b %e %H:%M:%S %Y GMT")
        .ok()
        .map(|dt| dt.and_utc());
    let dias_restantes = validade.map(|v| (v - chrono::Utc::now()).num_days());
    if dias_restantes.is_some_and(|d| d < 0) {
        return Err(AppError::BadRequest("certificado vencido — envie um certificado válido".to_string()));
    }

    // Repassa pro Jubilados exatamente no contrato dele (confirmado lendo
    // EmpresaController.cs: PUT /api/empresa/{id}/certificado, body
    // { base64, senha, validade }) -- nunca fica com cópia local depois disso.
    let base = state.jubilados_api_url.trim_end_matches('/');
    let resp = state
        .http
        .put(format!("{base}/api/empresa/{empresa_id}/certificado"))
        .header("x-internal-key", state.jubilados_internal_key.as_str())
        .json(&serde_json::json!({
            "base64": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &file_bytes),
            "senha": senha,
            "validade": validade,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("jubilados certificado request failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        // Nunca inclui o corpo da resposta de erro aqui -- poderia ecoar
        // senha/certificado de volta se o Jubilados os repetir no erro.
        return Err(AppError::Internal(format!("jubilados recusou o certificado: {status}")));
    }

    Ok(Json(CertificadoStatus { valido: true, titular, validade, dias_restantes }))
}

/// Espelho de `sync_delivery_preference` — reflete o `jubilados_empresa_id`
/// resolvido acima em `tenant_fiscal_settings` no ecommerce-api, ligando
/// junto a feature `emissao_fiscal`.
#[derive(Debug, Serialize, Deserialize)]
pub struct DeliveryStatusOutput {
    pub connected: bool,
    pub connected_at: Option<String>,
}

/// Meu Plano → Integrações consulta isso pra saber se mostra "Uber Direct
/// conectado" ou o formulário de credenciais -- a plataforma nunca guarda
/// o client_secret, só pergunta pro motor de loja (dono de verdade do dado).
pub async fn get_delivery_status(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<DeliveryStatusOutput>, AppError> {
    let slug: Option<(Option<String>,)> = sqlx::query_as("SELECT slug FROM subscribers WHERE id = $1")
        .bind(&claims.sub)
        .fetch_optional(&state.pool)
        .await?;
    let Some(slug) = slug.and_then(|(s,)| s).filter(|s| !s.trim().is_empty()) else {
        return Ok(Json(DeliveryStatusOutput { connected: false, connected_at: None }));
    };
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(Json(DeliveryStatusOutput { connected: false, connected_at: None }));
    }
    let url = format!(
        "{}/internal/delivery-status?tenant_slug={}",
        state.ecommerce_internal_url.trim_end_matches('/'),
        urlencoding::encode(&slug)
    );
    let resp = state
        .http
        .get(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("delivery-status unreachable: {e}")))?;
    if !resp.status().is_success() {
        return Ok(Json(DeliveryStatusOutput { connected: false, connected_at: None }));
    }
    let parsed: DeliveryStatusOutput = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("delivery-status parse failed: {e}")))?;
    Ok(Json(parsed))
}

#[derive(Debug, Deserialize)]
pub struct UberDirectInput {
    pub client_id: String,
    pub client_secret: String,
    pub customer_id: String,
    #[serde(default)]
    pub pickup_city: Option<String>,
    #[serde(default)]
    pub pickup_state: Option<String>,
}

/// Repassa as credenciais que o lojista colou (do dashboard dele em
/// direct.uber.com → Management → Developer) pro motor de loja -- a
/// plataforma nunca persiste isso, só encaminha uma vez.
pub async fn conectar_uber_direct(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<UberDirectInput>,
) -> Result<Json<DeliveryStatusOutput>, AppError> {
    if body.client_id.trim().is_empty() || body.client_secret.trim().is_empty() || body.customer_id.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Client ID, Client Secret e Customer ID são obrigatórios".to_string(),
        ));
    }
    let slug: Option<(Option<String>,)> = sqlx::query_as("SELECT slug FROM subscribers WHERE id = $1")
        .bind(&claims.sub)
        .fetch_optional(&state.pool)
        .await?;
    let slug = slug
        .and_then(|(s,)| s)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::BadRequest("conclua o cadastro da loja em /onboarding antes de conectar entregas".to_string()))?;
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal(
            "integração de entregas não configurada neste ambiente".to_string(),
        ));
    }
    let url = format!(
        "{}/internal/sync-delivery-credentials",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "provider": "uber_direct",
            "credentials": {
                "client_id": body.client_id,
                "client_secret": body.client_secret,
                "customer_id": body.customer_id,
            },
            "pickup_city": body.pickup_city,
            "pickup_state": body.pickup_state,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-delivery-credentials unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("não foi possível conectar o Uber Direct: {status} {text}")));
    }
    Ok(Json(DeliveryStatusOutput { connected: true, connected_at: Some(chrono::Utc::now().to_rfc3339()) }))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CfopOutput {
    pub codigo: String,
    pub descricao: String,
    pub contexto: String,
    pub is_default: bool,
}

async fn subscriber_slug(state: &AppState, subscriber_id: &str) -> Result<String, AppError> {
    let row: Option<(Option<String>,)> = sqlx::query_as("SELECT slug FROM subscribers WHERE id = $1")
        .bind(subscriber_id)
        .fetch_optional(&state.pool)
        .await?;
    row.and_then(|(s,)| s)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::BadRequest("conclua o cadastro da loja em /onboarding antes de configurar o fiscal".to_string()))
}

fn ecommerce_internal_url(state: &AppState, path: &str) -> Result<String, AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal("integração fiscal não configurada neste ambiente".to_string()));
    }
    Ok(format!("{}{}", state.ecommerce_internal_url.trim_end_matches('/'), path))
}

/// Catálogo de CFOP do tenant -- mesma tabela `tenant_cfops`/`fiscal_cfops`
/// que o painel da loja usa (migration 0053), só que acessado daqui pela
/// plataforma via chave interna (a loja não tem JWT de assinante, e o
/// contrário também é verdade).
pub async fn get_cfops(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<Vec<CfopOutput>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, "/internal/cfops")?;
    let resp = state
        .http
        .get(&url)
        .query(&[("tenant_slug", &slug)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("cfops unreachable: {e}")))?;
    let parsed: Vec<CfopOutput> = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("cfops parse failed: {e}")))?;
    Ok(Json(parsed))
}

#[derive(Debug, Deserialize)]
pub struct CfopSearchParams {
    #[serde(default)]
    pub q: String,
}

pub async fn search_cfops(
    State(state): State<AppState>,
    AuthSubscriber(_claims): AuthSubscriber,
    axum::extract::Query(q): axum::extract::Query<CfopSearchParams>,
) -> Result<Json<Vec<CfopOutput>>, AppError> {
    let url = ecommerce_internal_url(&state, "/internal/cfops/search")?;
    let resp = state
        .http
        .get(&url)
        .query(&[("q", &q.q)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("cfops search unreachable: {e}")))?;
    let parsed: Vec<CfopOutput> = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("cfops search parse failed: {e}")))?;
    Ok(Json(parsed))
}

#[derive(Debug, Deserialize)]
pub struct CfopCodigoInput {
    pub codigo: String,
}

async fn cfop_mutation(
    state: &AppState,
    slug: &str,
    path: &str,
    codigo: &str,
) -> Result<Vec<CfopOutput>, AppError> {
    let url = ecommerce_internal_url(state, path)?;
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&serde_json::json!({ "tenant_slug": slug, "codigo": codigo }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("cfops mutation unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("{status}: {text}")));
    }
    resp.json()
        .await
        .map_err(|e| AppError::Internal(format!("cfops mutation parse failed: {e}")))
}

pub async fn add_cfop(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<CfopCodigoInput>,
) -> Result<Json<Vec<CfopOutput>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    Ok(Json(cfop_mutation(&state, &slug, "/internal/cfops", &body.codigo).await?))
}

pub async fn set_default_cfop(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<CfopCodigoInput>,
) -> Result<Json<Vec<CfopOutput>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    Ok(Json(cfop_mutation(&state, &slug, "/internal/cfops/default", &body.codigo).await?))
}

pub async fn remove_cfop(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<CfopCodigoInput>,
) -> Result<Json<Vec<CfopOutput>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    Ok(Json(cfop_mutation(&state, &slug, "/internal/cfops/remove", &body.codigo).await?))
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct FiscalDefaultsOutput {
    pub cst_padrao: Option<String>,
    pub csosn_padrao: Option<String>,
    pub cest_padrao: Option<String>,
    pub cclass_trib_padrao: Option<String>,
}

/// CST/CSOSN, CEST e Classificação Tributária (IBS/CBS) padrão da empresa --
/// mesma lógica do catálogo de CFOP acima: cadastrado uma vez aqui, produto
/// sem valor específico herda isso na hora da emissão.
pub async fn get_fiscal_defaults(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<FiscalDefaultsOutput>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, "/internal/fiscal-defaults")?;
    let resp = state
        .http
        .get(&url)
        .query(&[("tenant_slug", &slug)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-defaults unreachable: {e}")))?;
    let parsed: FiscalDefaultsOutput = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-defaults parse failed: {e}")))?;
    Ok(Json(parsed))
}

pub async fn set_fiscal_defaults(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<FiscalDefaultsOutput>,
) -> Result<Json<FiscalDefaultsOutput>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, "/internal/fiscal-defaults")?;
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "cst_padrao": body.cst_padrao,
            "csosn_padrao": body.csosn_padrao,
            "cest_padrao": body.cest_padrao,
            "cclass_trib_padrao": body.cclass_trib_padrao,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-defaults save unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("{status}: {text}")));
    }
    let parsed: FiscalDefaultsOutput = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-defaults save parse failed: {e}")))?;
    Ok(Json(parsed))
}

/// Passthrough da tabela oficial de Classificação Tributária (IBS/CBS) --
/// mesma fonte real que o painel da loja usa (Portal do governo, via
/// Jubilados), só pra oferecer busca no cadastro de padrão em Integrações.
pub async fn classificacao_tributaria(
    State(state): State<AppState>,
    AuthSubscriber(_claims): AuthSubscriber,
) -> Result<Json<serde_json::Value>, AppError> {
    let url = ecommerce_internal_url(&state, "/internal/classificacao-tributaria")?;
    let resp = state
        .http
        .get(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("classificacao-tributaria unreachable: {e}")))?;
    let parsed: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("classificacao-tributaria parse failed: {e}")))?;
    Ok(Json(parsed))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FiscalProfileDto {
    pub id: String,
    pub nome: String,
    pub cfop: Option<String>,
    pub cst: Option<String>,
    pub csosn: Option<String>,
    pub cclass_trib: Option<String>,
    pub is_default: bool,
    pub allowed_cfops: Vec<String>,
    pub escopo: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct FiscalProfileInput {
    pub nome: String,
    #[serde(default)]
    pub cfop: Option<String>,
    #[serde(default)]
    pub cst: Option<String>,
    #[serde(default)]
    pub csosn: Option<String>,
    #[serde(default)]
    pub cclass_trib: Option<String>,
    #[serde(default)]
    pub allowed_cfops: Vec<String>,
    #[serde(default)]
    pub escopo: Option<String>,
}

async fn fiscal_profiles_parse(resp: reqwest::Response) -> Result<Vec<FiscalProfileDto>, AppError> {
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!("{status}: {text}")));
    }
    resp.json()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles parse failed: {e}")))
}

/// Perfis fiscais (migration 0056) -- mesma tabela do painel da loja
/// (ecommerce/backend routes/fiscal_profiles.rs), agora gerenciada também
/// por aqui (Meu Plano -> Financeiro -> Fiscal) via proxy de chave interna.
pub async fn list_fiscal_profiles(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<Vec<FiscalProfileDto>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, "/internal/fiscal-profiles")?;
    let resp = state
        .http
        .get(&url)
        .query(&[("tenant_slug", &slug)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles unreachable: {e}")))?;
    Ok(Json(fiscal_profiles_parse(resp).await?))
}

pub async fn create_fiscal_profile(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<FiscalProfileInput>,
) -> Result<Json<Vec<FiscalProfileDto>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, "/internal/fiscal-profiles")?;
    let mut payload = serde_json::to_value(&body).unwrap_or_default();
    payload["tenant_slug"] = serde_json::Value::String(slug);
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles unreachable: {e}")))?;
    Ok(Json(fiscal_profiles_parse(resp).await?))
}

pub async fn update_fiscal_profile(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Path(id): Path<String>,
    Json(body): Json<FiscalProfileInput>,
) -> Result<Json<Vec<FiscalProfileDto>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, &format!("/internal/fiscal-profiles/{id}"))?;
    let mut payload = serde_json::to_value(&body).unwrap_or_default();
    payload["tenant_slug"] = serde_json::Value::String(slug);
    let resp = state
        .http
        .put(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles unreachable: {e}")))?;
    Ok(Json(fiscal_profiles_parse(resp).await?))
}

pub async fn delete_fiscal_profile(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Path(id): Path<String>,
) -> Result<Json<Vec<FiscalProfileDto>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, &format!("/internal/fiscal-profiles/{id}"))?;
    let resp = state
        .http
        .delete(&url)
        .query(&[("tenant_slug", &slug)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles unreachable: {e}")))?;
    Ok(Json(fiscal_profiles_parse(resp).await?))
}

pub async fn set_default_fiscal_profile(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Path(id): Path<String>,
) -> Result<Json<Vec<FiscalProfileDto>>, AppError> {
    let slug = subscriber_slug(&state, &claims.sub).await?;
    let url = ecommerce_internal_url(&state, &format!("/internal/fiscal-profiles/{id}/default"))?;
    let resp = state
        .http
        .put(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .json(&serde_json::json!({ "tenant_slug": slug }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-profiles unreachable: {e}")))?;
    Ok(Json(fiscal_profiles_parse(resp).await?))
}

async fn sync_fiscal_config(state: &AppState, slug: &str, empresa_id: &str, ambiente: &str) -> Result<(), AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(());
    }
    let base = state.ecommerce_internal_url.trim_end_matches('/');

    // Lê os toggles/cadastro de serviço ATUAIS antes de sincronizar --
    // sem isso, todo "Salvar dados fiscais" (formulário pesado de empresa)
    // resetava emitir_produto/emitir_servico pra `false` de volta (payload
    // abaixo nunca os incluía, e o INSERT ON CONFLICT do lado do
    // ecommerce-api sobrescreve com o que vier aqui) -- bug real: o
    // lojista ligava o toggle, editava qualquer outro campo da empresa, e
    // a área fiscal sumia sozinha nas próximas telas sem ele ter mexido no
    // checkbox. Preserva o que já estava salvo.
    let current = state
        .http
        .get(format!("{base}/internal/fiscal-toggles"))
        .query(&[("tenant_slug", slug)])
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .ok();
    let (emitir_produto, emitir_servico, codigo_servico_municipal, aliquota_iss, regime_especial_tributacao) =
        match current {
            Some(r) if r.status().is_success() => {
                let v: serde_json::Value = r.json().await.unwrap_or_default();
                (
                    v.get("emitir_produto").and_then(|x| x.as_bool()).unwrap_or(false),
                    v.get("emitir_servico").and_then(|x| x.as_bool()).unwrap_or(false),
                    v.get("codigo_servico_municipal").and_then(|x| x.as_str()).map(str::to_string),
                    v.get("aliquota_iss").and_then(|x| x.as_f64()),
                    v.get("regime_especial_tributacao").and_then(|x| x.as_str()).map(str::to_string),
                )
            }
            _ => (false, false, None, None, None),
        };

    let url = format!("{base}/internal/sync-fiscal-config");
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "jubilados_empresa_id": empresa_id,
            "ambiente": ambiente,
            "auto_emitir": false,
            "emitir_produto": emitir_produto,
            "emitir_servico": emitir_servico,
            "codigo_servico_municipal": codigo_servico_municipal,
            "aliquota_iss": aliquota_iss,
            "regime_especial_tributacao": regime_especial_tributacao,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-fiscal-config unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("sync-fiscal-config failed: {status} {text}")));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct FiscalTogglesInput {
    pub emitir_produto: bool,
    pub emitir_servico: bool,
    #[serde(default)]
    pub codigo_servico_municipal: Option<String>,
    #[serde(default)]
    pub aliquota_iss: Option<f64>,
    #[serde(default)]
    pub regime_especial_tributacao: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FiscalTogglesOutput {
    pub emitir_produto: bool,
    pub emitir_servico: bool,
    pub codigo_servico_municipal: Option<String>,
    pub aliquota_iss: Option<f64>,
    pub regime_especial_tributacao: Option<String>,
}

const EMPTY_FISCAL_TOGGLES: FiscalTogglesOutput = FiscalTogglesOutput {
    emitir_produto: false,
    emitir_servico: false,
    codigo_servico_municipal: None,
    aliquota_iss: None,
    regime_especial_tributacao: None,
};

/// Lê os 2 toggles reais direto do ecommerce-api pra pré-popular os
/// checkboxes de `/meu-plano/integracoes` -- tenant que nunca configurou
/// nada fiscal (ou ainda não existe como tenant provisionado) recebe os 2
/// como `false`, nunca erro (loja nova/recém-assinada vê os checkboxes
/// desmarcados, não uma tela quebrada).
pub async fn get_fiscal_toggles(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
) -> Result<Json<FiscalTogglesOutput>, AppError> {
    let row: Option<(Option<String>,)> = sqlx::query_as("SELECT slug FROM subscribers WHERE id = $1")
        .bind(&claims.sub)
        .fetch_optional(&state.pool)
        .await?;
    let slug = row.and_then(|(s,)| s).unwrap_or_default();
    let slug = slug.trim();
    if slug.is_empty() || state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Ok(Json(EMPTY_FISCAL_TOGGLES));
    }
    let url = format!(
        "{}/internal/fiscal-toggles?tenant_slug={}",
        state.ecommerce_internal_url.trim_end_matches('/'),
        urlencoding::encode(slug)
    );
    let resp = state
        .http
        .get(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-toggles unreachable: {e}")))?;
    if !resp.status().is_success() {
        // Tenant ainda não provisionado no ecommerce-api (ex: onboarding
        // não terminou) -- não é erro pro lojista, só não tem nada ligado.
        return Ok(Json(EMPTY_FISCAL_TOGGLES));
    }
    let out: FiscalTogglesOutput = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("fiscal-toggles parse: {e}")))?;
    Ok(Json(out))
}

/// Salva os 2 toggles (independente do formulário pesado de cadastro da
/// empresa, que exige CNPJ/endereço/etc obrigatórios) -- exige que a
/// empresa já tenha sido cadastrada uma vez (tem que existir
/// `jubilados_empresa_id`), senão não há em cima do quê ligar/desligar
/// emissão.
pub async fn salvar_fiscal_toggles(
    State(state): State<AppState>,
    AuthSubscriber(claims): AuthSubscriber,
    Json(body): Json<FiscalTogglesInput>,
) -> Result<StatusCode, AppError> {
    let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT slug, jubilados_empresa_id::text, fiscal_ambiente FROM subscribers WHERE id = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(&state.pool)
    .await?;
    let (slug_opt, empresa_id_opt, ambiente_opt) =
        row.ok_or_else(|| AppError::NotFound("assinante não encontrado".to_string()))?;
    let slug = slug_opt.unwrap_or_default();
    let Some(empresa_id) = empresa_id_opt else {
        return Err(AppError::BadRequest(
            "salve os dados da empresa antes de ativar a emissão fiscal".to_string(),
        ));
    };
    let ambiente = ambiente_opt.unwrap_or_else(|| "homologacao".to_string());

    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal(
            "módulo fiscal não configurado neste ambiente".to_string(),
        ));
    }
    let url = format!(
        "{}/internal/sync-fiscal-config",
        state.ecommerce_internal_url.trim_end_matches('/')
    );
    let resp = state
        .http
        .post(&url)
        .header("x-internal-key", state.ecommerce_internal_key.as_str())
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "tenant_slug": slug,
            "jubilados_empresa_id": empresa_id,
            "ambiente": ambiente,
            "cfop_padrao_saida": null,
            "auto_emitir": false,
            "emitir_produto": body.emitir_produto,
            "emitir_servico": body.emitir_servico,
            "codigo_servico_municipal": body.codigo_servico_municipal,
            "aliquota_iss": body.aliquota_iss,
            "regime_especial_tributacao": body.regime_especial_tributacao,
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("sync-fiscal-config unreachable: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("sync-fiscal-config failed: {status} {text}")));
    }
    Ok(StatusCode::NO_CONTENT)
}

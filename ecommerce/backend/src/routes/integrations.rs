//! Integrações vistas pela LOJA (admin autenticado; tudo filtrado pelo
//! tenant das claims) + webhooks públicos dos provedores.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Html;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::auth::AdminUser;
use crate::delivery::providers::entrega99;
use crate::delivery::DeliveryStatus;
use crate::error::AppError;
use crate::features::{self, Feature};
use crate::integrations::{self, food99, melhorenvio, payments, Mode};
use crate::state::AppState;
use crate::tenant;

/// Chaves que a loja pode gravar. Modo, URL base e segredos de aplicação são
/// só do Super Admin (uma loja nunca redireciona chamadas pra outro host).
fn tenant_keys(code: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match code {
        "99food" => (&["app_shop_id"], &[]),
        "melhorenvio" => (
            &["from_postal_code", "sender_name", "sender_phone", "sender_email", "sender_document", "sender_address", "sender_number", "sender_district", "sender_city", "sender_state"],
            &["access_token"],
        ),
        "mercadopago" => (&[], &["access_token"]),
        "pagseguro" => (&[], &["token"]),
        "stripe" => (&[], &["secret_key"]),
        "whatsapp" => (&["phone_number_id", "template_name", "template_language"], &["access_token"]),
        _ => (&[], &[]),
    }
}

async fn gate(state: &AppState, tenant_id: &str) -> Result<(), AppError> {
    features::require_feature(&state.pool, tenant_id, Feature::Integracoes).await
}

pub async fn list(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let rows: Vec<(String, String, String, bool, String, Option<bool>, Option<Value>, Option<Value>)> = sqlx::query_as(
        "SELECT p.code, p.name, p.category, p.enabled, p.mode, t.enabled, t.config, t.secrets \
         FROM platform_integrations p LEFT JOIN tenant_integrations t ON t.code = p.code AND t.tenant_id = $1 \
         ORDER BY p.category, p.name",
    )
    .bind(&claims.tenant_id)
    .fetch_all(&state.pool)
    .await?;
    let out: Vec<Value> = rows
        .into_iter()
        .map(|(code, name, category, global_enabled, mode, enabled, config, secrets)| {
            let (config_keys, secret_keys) = tenant_keys(&code);
            let saved: Vec<String> = secrets
                .and_then(|s| s.as_object().map(|o| o.keys().cloned().collect()))
                .unwrap_or_default();
            json!({
                "code": code, "name": name, "category": category, "mode": mode,
                "platform_enabled": global_enabled, "enabled": global_enabled && enabled.unwrap_or(true),
                "config": config.unwrap_or_else(|| json!({})), "config_keys": config_keys,
                "secret_keys": secret_keys, "secrets_saved": saved,
            })
        })
        .collect();
    Ok(Json(Value::Array(out)))
}

#[derive(Debug, Deserialize)]
pub struct TenantIntegrationInput {
    pub enabled: bool,
    #[serde(default)]
    pub config: Map<String, Value>,
    #[serde(default)]
    pub secrets: Map<String, Value>,
}

fn filter_keys(input: Map<String, Value>, allowed: &[&str]) -> Result<Map<String, Value>, AppError> {
    for key in input.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(AppError::BadRequest(format!("campo não permitido: {key}")));
        }
    }
    Ok(input)
}

pub async fn update(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path(code): Path<String>,
    Json(body): Json<TenantIntegrationInput>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let (config_keys, secret_keys) = tenant_keys(&code);
    let config = filter_keys(body.config, config_keys)?;
    // Segredo vazio = manter o salvo.
    let secrets: Map<String, Value> = filter_keys(body.secrets, secret_keys)?
        .into_iter()
        .filter(|(_, v)| v.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false))
        .collect();
    if let Some(shop) = config.get("app_shop_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let taken: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM tenant_integrations WHERE code = $1 AND config->>'app_shop_id' = $2 AND tenant_id <> $3 \
             UNION SELECT 1 FROM tenants WHERE slug = $2 AND id <> $3",
        )
        .bind(&code)
        .bind(shop)
        .bind(&claims.tenant_id)
        .fetch_optional(&state.pool)
        .await?;
        if taken.is_some() {
            return Err(AppError::Conflict("esse identificador de loja já está em uso".to_string()));
        }
    }
    sqlx::query(
        "INSERT INTO tenant_integrations (tenant_id, code, enabled, config, secrets) \
         SELECT $1, code, $3, $4, $5 FROM platform_integrations WHERE code = $2 \
         ON CONFLICT (tenant_id, code) DO UPDATE SET enabled = $3, \
           config = tenant_integrations.config || $4, secrets = tenant_integrations.secrets || $5, updated_at = now()",
    )
    .bind(&claims.tenant_id)
    .bind(&code)
    .bind(body.enabled)
    .bind(Value::Object(config))
    .bind(Value::Object(secrets))
    .execute(&state.pool)
    .await?;
    list(State(state), AdminUser(claims)).await
}

async fn rows_json(state: &AppState, sql: &str, tenant_id: &str) -> Result<Json<Value>, AppError> {
    let wrapped = format!("SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM ({sql}) q");
    let value: Value = sqlx::query_scalar(&wrapped).bind(tenant_id).fetch_one(&state.pool).await?;
    Ok(Json(value))
}

pub async fn logs(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    rows_json(
        &state,
        "SELECT id, code, direction, operation, mode, ok, error, created_at FROM integration_logs \
         WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100",
        &claims.tenant_id,
    )
    .await
}

pub async fn whatsapp_messages(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    rows_json(
        &state,
        "SELECT id, direction, phone, body, status, mode, error, created_at FROM whatsapp_messages \
         WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100",
        &claims.tenant_id,
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct TestMessage {
    pub phone: String,
    pub message: String,
}

pub async fn whatsapp_test(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(body): Json<TestMessage>,
) -> Result<Json<Value>, AppError> {
    if body.message.trim().is_empty() || crate::whatsapp::digits_only(&body.phone).len() < 10 {
        return Err(AppError::BadRequest("informe telefone com DDD e a mensagem".to_string()));
    }
    let store = tenant::load_tenant(&state.pool, &claims.tenant_id).await?;
    let ok = crate::whatsapp::notify_sequential(&state, &store.whatsapp_instance, &body.phone, body.message.trim()).await;
    if ok {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(AppError::BadRequest("mensagem não enviada — veja o histórico e a configuração do WhatsApp".to_string()))
    }
}

// ───────────────────────── 99Food ─────────────────────────

pub async fn food99_orders(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    rows_json(
        &state,
        "SELECT f.id, f.external_order_id, f.status, f.mode, f.order_id, f.created_at, o.customer_name, o.total, o.status AS order_status \
         FROM food99_orders f LEFT JOIN orders o ON o.id = f.order_id WHERE f.tenant_id = $1 ORDER BY f.created_at DESC LIMIT 100",
        &claims.tenant_id,
    )
    .await
}

/// Gera um `orderNew` no formato oficial e passa pelo mesmo caminho do webhook.
pub async fn food99_simulate(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "99food").await?;
    if i.mode != Mode::Simulado {
        return Err(AppError::BadRequest("simulação só no modo simulado".to_string()));
    }
    let shop = i.setting("app_shop_id").unwrap_or_else(|| claims.tenant_id.clone());
    let payload = food99::sample_order(&state.pool, &claims.tenant_id, &shop).await?;
    let outcome = food99::import_order(&state, &claims.tenant_id, &payload, i.mode).await?;
    integrations::log(&state.pool, Some(&claims.tenant_id), &i, "in", "orderNew", payload, Ok(&json!(outcome))).await;
    Ok(Json(json!(outcome)))
}

pub async fn food99_action(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path((id, action)): Path<(String, String)>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let action = food99::Action::parse(&action).ok_or_else(|| AppError::BadRequest("ação inválida".to_string()))?;
    food99::apply_action(&state, &claims.tenant_id, &id, action).await?;
    food99_orders(State(state), AdminUser(claims)).await
}

pub async fn food99_webhook(State(state): State<AppState>, headers: HeaderMap, body: axum::body::Bytes) -> (StatusCode, Json<Value>) {
    match handle_food99(&state, &headers, &body).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "errno": 0, "errmsg": "ok" }))),
        Err(e) => {
            let status = match e {
                AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
                AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::BAD_REQUEST,
            };
            (status, Json(json!({ "errno": 1, "errmsg": e.message() })))
        }
    }
}

async fn handle_food99(state: &AppState, headers: &HeaderMap, body: &[u8]) -> Result<(), AppError> {
    let global = integrations::require(&state.pool, None, "99food").await?;
    let signature = headers.get("didi-header-sign").and_then(|v| v.to_str().ok());
    match global.secret_opt("app_secret") {
        Some(secret) => {
            if !food99::verify_signature(body, &secret, signature) {
                return Err(AppError::Unauthorized("assinatura inválida".to_string()));
            }
        }
        None => return Err(AppError::Unauthorized("app_secret não configurado".to_string())),
    }
    let payload: Value = serde_json::from_slice(body).map_err(|_| AppError::BadRequest("JSON inválido".to_string()))?;
    let shop = payload.get("app_shop_id").and_then(|v| v.as_str()).unwrap_or("");
    let tenant_id = food99::tenant_for_shop(&state.pool, shop)
        .await?
        .ok_or_else(|| AppError::NotFound("loja não encontrada".to_string()))?;
    let i = integrations::require(&state.pool, Some(&tenant_id), "99food").await?;
    let kind = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
    integrations::log(&state.pool, Some(&tenant_id), &i, "in", kind, payload.clone(), Ok(&json!({ "recebido": true }))).await;
    let external = payload
        .pointer("/data/order_id")
        .map(|v| v.to_string().trim_matches('"').to_string())
        .unwrap_or_default();
    match kind {
        "orderNew" => {
            food99::import_order(state, &tenant_id, &payload, i.mode).await?;
        }
        "orderCancel" | "orderFinish" => {
            let status = if kind == "orderCancel" { "cancelado" } else { "entregue" };
            sqlx::query("UPDATE food99_orders SET status = $1, updated_at = now() WHERE tenant_id = $2 AND external_order_id = $3")
                .bind(status)
                .bind(&tenant_id)
                .bind(&external)
                .execute(&state.pool)
                .await?;
        }
        _ => {}
    }
    Ok(())
}

// ───────────────────────── 99Entrega (simulador) ─────────────────────────

pub async fn delivery_simulate_advance(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path(order_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "99entrega").await?;
    if i.mode != Mode::Simulado {
        return Err(AppError::BadRequest("simulação só no modo simulado".to_string()));
    }
    let mut tx = tenant::tenant_tx(&state.pool, &claims.tenant_id).await?;
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT d.id, d.status FROM deliveries d WHERE d.tenant_id = $1 AND d.order_id = $2 \
         AND EXISTS (SELECT 1 FROM delivery_attempts a WHERE a.delivery_id = d.id AND a.provider = '99entrega' AND a.status <> 'failed') \
         ORDER BY d.created_at DESC LIMIT 1 FOR UPDATE",
    )
    .bind(&claims.tenant_id)
    .bind(&order_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (delivery_id, current) = row.ok_or_else(|| AppError::NotFound("nenhuma corrida 99Entrega neste pedido".to_string()))?;
    let next = DeliveryStatus::parse(&current)
        .and_then(entrega99::next_simulated_status)
        .ok_or_else(|| AppError::Conflict(format!("corrida já encerrada ({current})")))?;
    sqlx::query(
        "UPDATE deliveries SET status = $1, courier = COALESCE(courier, $2), updated_at = now()::text, \
         history = history || jsonb_build_array(jsonb_build_object('status', $1::text, 'em', now())) WHERE id = $3",
    )
    .bind(next.as_str())
    .bind(entrega99::simulated_courier())
    .bind(&delivery_id)
    .execute(&mut *tx)
    .await?;
    // Reflete no pedido para Kanban/cliente.
    let order_status = match next {
        DeliveryStatus::PickedUp => Some("em_rota_de_entrega"),
        DeliveryStatus::Delivered => Some("entregue"),
        _ => None,
    };
    if let Some(s) = order_status {
        sqlx::query(
            "UPDATE orders SET status = $1, updated_at = now()::text WHERE tenant_id = $2 AND id = $3 \
             AND status NOT IN ('concluido', 'cancelado')",
        )
        .bind(s)
        .bind(&claims.tenant_id)
        .bind(&order_id)
        .execute(&mut *tx)
        .await?;
    }
    let out: Value = sqlx::query_scalar(
        "SELECT to_jsonb(q) FROM (SELECT id, status, courier, history FROM deliveries WHERE id = $1) q",
    )
    .bind(&delivery_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    integrations::log(&state.pool, Some(&claims.tenant_id), &i, "in", "status", json!({ "pedido": order_id }), Ok(&out)).await;
    Ok(Json(out))
}

// ───────────────────────── Envios (Melhor Envio) ─────────────────────────

#[derive(Debug, Deserialize)]
pub struct QuoteInput {
    #[serde(default)]
    pub from_postal_code: Option<String>,
    pub to_postal_code: String,
    pub package: melhorenvio::Package,
}

fn origin(i: &integrations::Integration, given: Option<&str>) -> Result<String, AppError> {
    given
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| i.setting("from_postal_code"))
        .ok_or_else(|| AppError::BadRequest("configure o CEP de origem em Integrações → Melhor Envio".to_string()))
}

pub async fn shipping_quote(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(body): Json<QuoteInput>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "melhorenvio").await?;
    let from = origin(&i, body.from_postal_code.as_deref())?;
    let quotes = melhorenvio::quote(&state, &claims.tenant_id, &i, &from, &body.to_postal_code, &body.package).await?;
    Ok(Json(json!({ "mode": i.mode, "services": quotes })))
}

/// Cotação pública para a vitrine: só CEP de destino; origem e embalagem vêm
/// da configuração da loja.
pub async fn public_shipping_quote(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(body): Json<HashMap<String, Value>>,
) -> Result<Json<Value>, AppError> {
    let row: Option<(String,)> = sqlx::query_as("SELECT id FROM tenants WHERE slug = $1 AND status = 'ativo'")
        .bind(&slug)
        .fetch_optional(&state.pool)
        .await?;
    let (tenant_id,) = row.ok_or_else(|| AppError::NotFound("loja não encontrada".to_string()))?;
    gate(&state, &tenant_id).await?;
    let i = integrations::require(&state.pool, Some(&tenant_id), "melhorenvio").await?;
    let to = body.get("to_postal_code").and_then(|v| v.as_str()).unwrap_or("");
    let package = melhorenvio::Package { width_cm: 20.0, height_cm: 10.0, length_cm: 30.0, weight_kg: 1.0, insurance_value: 0.0 };
    let quotes = melhorenvio::quote(&state, &tenant_id, &i, &origin(&i, None)?, to, &package).await?;
    Ok(Json(json!({ "mode": i.mode, "services": quotes })))
}

#[derive(Debug, Deserialize)]
pub struct ShipmentInput {
    #[serde(default)]
    pub order_id: Option<String>,
    pub service_id: String,
    pub to_postal_code: String,
    #[serde(default)]
    pub recipient: Map<String, Value>,
    pub package: melhorenvio::Package,
}

const SHIPMENT_SELECT: &str = "SELECT id, order_id, mode, service_name, carrier, price, delivery_days, status, tracking_code, label_url, recipient, history, created_at FROM shipments WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100";

pub async fn shipments(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    rows_json(&state, SHIPMENT_SELECT, &claims.tenant_id).await
}

pub async fn create_shipment(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(body): Json<ShipmentInput>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "melhorenvio").await?;
    if let Some(order_id) = &body.order_id {
        let found: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM orders WHERE tenant_id = $1 AND id = $2")
            .bind(&claims.tenant_id)
            .bind(order_id)
            .fetch_optional(&state.pool)
            .await?;
        if found.is_none() {
            return Err(AppError::NotFound("pedido não encontrado".to_string()));
        }
    }
    let from = origin(&i, None)?;
    // Preço sempre recotado no servidor.
    let service = melhorenvio::quote(&state, &claims.tenant_id, &i, &from, &body.to_postal_code, &body.package)
        .await?
        .into_iter()
        .find(|s| s.service_id == body.service_id)
        .ok_or_else(|| AppError::BadRequest("serviço indisponível para este destino".to_string()))?;
    let store = tenant::load_tenant(&state.pool, &claims.tenant_id).await?;
    let sender = json!({
        "name": i.setting("sender_name").unwrap_or(store.name), "phone": i.setting("sender_phone"), "email": i.setting("sender_email"),
        "document": i.setting("sender_document"), "address": i.setting("sender_address"), "number": i.setting("sender_number"),
        "district": i.setting("sender_district"), "city": i.setting("sender_city"), "state_abbr": i.setting("sender_state"),
        "postal_code": melhorenvio::cep(&from)?,
    });
    let mut recipient = body.recipient.clone();
    recipient.insert("postal_code".to_string(), Value::String(melhorenvio::cep(&body.to_postal_code)?));
    let recipient = Value::Object(recipient);
    let cart = melhorenvio::add_to_cart(&state, &claims.tenant_id, &i, &service, &sender, &recipient, &body.package).await?;
    sqlx::query(
        "INSERT INTO shipments (tenant_id, order_id, mode, service_id, service_name, carrier, price, delivery_days, external_id, sender, recipient, package, history) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, jsonb_build_array(jsonb_build_object('status', 'no_carrinho', 'em', now())))",
    )
    .bind(&claims.tenant_id)
    .bind(&body.order_id)
    .bind(i.mode.as_str())
    .bind(&service.service_id)
    .bind(&service.service_name)
    .bind(&service.carrier)
    .bind(cart.price)
    .bind(service.delivery_days)
    .bind(&cart.external_id)
    .bind(&sender)
    .bind(&recipient)
    .bind(json!(body.package))
    .execute(&state.pool)
    .await?;
    shipments(State(state), AdminUser(claims)).await
}

async fn set_shipment(state: &AppState, id: &str, status: &str, tracking: Option<&str>, label: Option<&str>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE shipments SET status = $1, tracking_code = COALESCE($2, tracking_code), label_url = COALESCE($3, label_url), updated_at = now(), \
         history = history || jsonb_build_array(jsonb_build_object('status', $1::text, 'em', now())) WHERE id = $4",
    )
    .bind(status)
    .bind(tracking)
    .bind(label)
    .bind(id)
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn shipment_action(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path((id, action)): Path<(String, String)>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let row: Option<(String, Option<String>, String)> =
        sqlx::query_as("SELECT status, external_id, mode FROM shipments WHERE tenant_id = $1 AND id = $2")
            .bind(&claims.tenant_id)
            .bind(&id)
            .fetch_optional(&state.pool)
            .await?;
    let (status, external_id, mode) = row.ok_or_else(|| AppError::NotFound("envio não encontrado".to_string()))?;
    let external_id = external_id.unwrap_or_default();
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "melhorenvio").await?;
    if i.mode.as_str() != mode {
        return Err(AppError::Conflict(format!("este envio foi criado no modo {mode}")));
    }
    match action.as_str() {
        // Compra o frete e gera a etiqueta.
        "comprar" => {
            if status != "no_carrinho" && status != "pago" {
                return Err(AppError::Conflict(format!("envio já está \"{status}\"")));
            }
            if status == "no_carrinho" {
                melhorenvio::checkout(&state, &claims.tenant_id, &i, &external_id).await?;
                set_shipment(&state, &id, "pago", None, None).await?;
            }
            let local = format!("{}/api/public/shipments/{id}/label", state.backend_public_url.trim_end_matches('/'));
            let label = melhorenvio::generate_label(&state, &claims.tenant_id, &i, &external_id, &local).await?;
            set_shipment(&state, &id, "etiqueta_gerada", label.tracking_code.as_deref(), Some(&label.url)).await?;
        }
        "rastrear" => {
            if i.mode == Mode::Simulado {
                let next = melhorenvio::next_simulated_status(&status)
                    .ok_or_else(|| AppError::Conflict(format!("sem próxima etapa a partir de \"{status}\"")))?;
                set_shipment(&state, &id, next, None, None).await?;
            } else {
                let (new_status, code) = melhorenvio::tracking(&state, &claims.tenant_id, &i, &external_id).await?;
                set_shipment(&state, &id, new_status.unwrap_or(&status), code.as_deref(), None).await?;
            }
        }
        "cancelar" => {
            if matches!(status.as_str(), "postado" | "em_transito" | "entregue" | "cancelado") {
                return Err(AppError::Conflict(format!("não é possível cancelar um envio \"{status}\"")));
            }
            melhorenvio::cancel(&state, &claims.tenant_id, &i, &external_id).await?;
            set_shipment(&state, &id, "cancelado", None, None).await?;
        }
        _ => return Err(AppError::BadRequest("ação inválida".to_string())),
    }
    shipments(State(state), AdminUser(claims)).await
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Etiqueta do modo simulado (o id aleatório funciona como link de capacidade).
pub async fn shipment_label(State(state): State<AppState>, Path(id): Path<String>) -> Result<Html<String>, AppError> {
    let row: Option<(String, String, Option<String>, Value, Value)> = sqlx::query_as(
        "SELECT carrier, service_name, tracking_code, sender, recipient FROM shipments WHERE id = $1 AND mode = 'simulado'",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?;
    let (carrier, service, tracking, sender, recipient) = row.ok_or_else(|| AppError::NotFound("etiqueta não encontrada".to_string()))?;
    let party = |v: &Value| {
        ["name", "address", "number", "district", "city", "state_abbr", "postal_code"]
            .iter()
            .filter_map(|k| v.get(*k).and_then(|x| x.as_str()))
            .map(escape)
            .collect::<Vec<_>>()
            .join(" · ")
    };
    Ok(Html(format!(
        "<!doctype html><meta charset=utf-8><title>Etiqueta simulada</title><body style='font:16px sans-serif;max-width:420px;margin:24px auto;border:2px dashed #000;padding:16px'>\
         <h2 style='color:#b00;margin:0'>SIMULAÇÃO — SEM VALOR POSTAL</h2><h3>{} {}</h3><p><b>Rastreio:</b> {}</p><p><b>Remetente:</b> {}</p><p><b>Destinatário:</b> {}</p><button onclick='print()'>Imprimir</button></body>",
        escape(&carrier), escape(&service), escape(tracking.as_deref().unwrap_or("—")), party(&sender), party(&recipient)
    )))
}

// ───────────────────────── Pagamentos ─────────────────────────

const PAYMENT_SELECT: &str = "SELECT id, order_id, provider, method, amount, status, mode, external_id, checkout_url, pix_copia_cola, error, history, created_at FROM payment_transactions WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100";

pub async fn payment_list(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    rows_json(&state, PAYMENT_SELECT, &claims.tenant_id).await
}

#[derive(Debug, Deserialize)]
pub struct PaymentInput {
    pub provider: String,
    pub method: String,
    #[serde(default)]
    pub order_id: Option<String>,
    #[serde(default)]
    pub amount: Option<f64>,
    #[serde(default)]
    pub payer_email: Option<String>,
    #[serde(default)]
    pub payer_document: Option<String>,
}

pub async fn payment_create(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(body): Json<PaymentInput>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    if !payments::PROVIDERS.contains(&body.provider.as_str()) || !payments::METHODS.contains(&body.method.as_str()) {
        return Err(AppError::BadRequest("provedor ou método inválido".to_string()));
    }
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), &body.provider).await?;
    // Com pedido, o valor vem do banco — nunca do navegador.
    let (amount, payer, description) = match &body.order_id {
        Some(order_id) => {
            let row: Option<(f64, String, String)> = sqlx::query_as(
                "SELECT total, customer_name, payment_status FROM orders WHERE tenant_id = $1 AND id = $2 AND status <> 'cancelado'",
            )
            .bind(&claims.tenant_id)
            .bind(order_id)
            .fetch_optional(&state.pool)
            .await?;
            let (total, name, paid) = row.ok_or_else(|| AppError::NotFound("pedido não encontrado".to_string()))?;
            if paid != "pendente" {
                return Err(AppError::Conflict("pedido já está pago".to_string()));
            }
            (total, name, format!("Pedido #{}", crate::orders_common::short_id(order_id)))
        }
        None => (body.amount.unwrap_or(0.0), "Cliente".to_string(), "Cobrança avulsa".to_string()),
    };
    if !amount.is_finite() || amount <= 0.0 {
        return Err(AppError::BadRequest("valor precisa ser maior que zero".to_string()));
    }
    let tx_id: String = sqlx::query_scalar(
        "INSERT INTO payment_transactions (tenant_id, order_id, provider, method, amount, mode) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(&claims.tenant_id)
    .bind(&body.order_id)
    .bind(&body.provider)
    .bind(&body.method)
    .bind(amount)
    .bind(i.mode.as_str())
    .fetch_one(&state.pool)
    .await?;
    let return_url = format!("{}/consultar", state.frontend_public_url.trim_end_matches('/'));
    let request = payments::ChargeRequest {
        tx_id: &tx_id,
        method: &body.method,
        amount,
        description: &description,
        payer_name: &payer,
        payer_email: body.payer_email.as_deref(),
        payer_document: body.payer_document.as_deref(),
        return_url: &return_url,
    };
    match payments::create_charge(&state, &claims.tenant_id, &i, &request).await {
        Ok(charge) => {
            sqlx::query("UPDATE payment_transactions SET external_id = $1, checkout_url = $2, pix_copia_cola = $3 WHERE id = $4")
                .bind(&charge.external_id)
                .bind(&charge.checkout_url)
                .bind(&charge.pix_copia_cola)
                .bind(&tx_id)
                .execute(&state.pool)
                .await?;
        }
        Err(e) => {
            sqlx::query("UPDATE payment_transactions SET status = 'falhou', error = $1, updated_at = now() WHERE id = $2")
                .bind(e.message())
                .bind(&tx_id)
                .execute(&state.pool)
                .await?;
            return Err(e);
        }
    }
    payment_list(State(state), AdminUser(claims)).await
}

#[derive(Debug, Deserialize)]
pub struct PaymentActionInput {
    #[serde(default)]
    pub outcome: Option<String>,
}

pub async fn payment_action(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path((id, action)): Path<(String, String)>,
    Json(body): Json<PaymentActionInput>,
) -> Result<Json<Value>, AppError> {
    gate(&state, &claims.tenant_id).await?;
    let row: Option<(String, String, Option<String>, f64, String)> = sqlx::query_as(
        "SELECT provider, status, external_id, amount, mode FROM payment_transactions WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&claims.tenant_id)
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?;
    let (provider, status, external_id, amount, mode) = row.ok_or_else(|| AppError::NotFound("transação não encontrada".to_string()))?;
    let external_id = external_id.unwrap_or_default();
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), &provider).await?;
    if i.mode.as_str() != mode {
        return Err(AppError::Conflict(format!("esta transação foi criada no modo {mode}")));
    }
    match action.as_str() {
        // Faz o papel do webhook do provedor (aprovado/recusado).
        "simular" => {
            if i.mode != Mode::Simulado {
                return Err(AppError::BadRequest("simulação só no modo simulado".to_string()));
            }
            let outcome = body.outcome.as_deref().unwrap_or("aprovado");
            if !matches!(outcome, "aprovado" | "recusado" | "falhou") {
                return Err(AppError::BadRequest("outcome deve ser aprovado, recusado ou falhou".to_string()));
            }
            payments::apply_status(&state.pool, &claims.tenant_id, &id, outcome, "webhook_simulado").await?;
            integrations::log(&state.pool, Some(&claims.tenant_id), &i, "in", "webhook", json!({ "transacao": id }), Ok(&json!({ "status": outcome }))).await;
        }
        "estornar" | "cancelar" => {
            let refund = action == "estornar";
            let target = if refund { "estornado" } else { "cancelado" };
            if !payments::transition_allowed(&status, target) {
                return Err(AppError::Conflict(format!("pagamento \"{status}\" não pode virar \"{target}\"")));
            }
            payments::reverse(&state, &claims.tenant_id, &i, &external_id, amount, refund).await?;
            payments::apply_status(&state.pool, &claims.tenant_id, &id, target, "painel").await?;
        }
        "atualizar" => {
            if i.mode == Mode::Real {
                if let Some(new_status) = payments::fetch_status(&state, &claims.tenant_id, &i, &external_id).await? {
                    payments::apply_status(&state.pool, &claims.tenant_id, &id, new_status, "consulta").await?;
                }
            }
        }
        _ => return Err(AppError::BadRequest("ação inválida".to_string())),
    }
    payment_list(State(state), AdminUser(claims)).await
}

async fn find_tx(state: &AppState, provider: &str, key: &str) -> Result<Option<(String, String, Option<String>)>, AppError> {
    Ok(sqlx::query_as(
        "SELECT tenant_id, id, external_id FROM payment_transactions WHERE provider = $1 AND (external_id = $2 OR id = $2) LIMIT 1",
    )
    .bind(provider)
    .bind(key)
    .fetch_optional(&state.pool)
    .await?)
}

pub async fn stripe_webhook(State(state): State<AppState>, headers: HeaderMap, body: axum::body::Bytes) -> Result<StatusCode, AppError> {
    let global = integrations::require(&state.pool, None, "stripe").await?;
    let secret = global.secret("webhook_secret").map_err(|_| AppError::Unauthorized("webhook_secret não configurado".to_string()))?;
    let header = headers.get("stripe-signature").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !payments::verify_stripe_signature(&secret, header, &body, chrono::Utc::now().timestamp()) {
        return Err(AppError::Unauthorized("assinatura inválida".to_string()));
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| AppError::BadRequest("JSON inválido".to_string()))?;
    let object_id = event.pointer("/data/object/id").and_then(|v| v.as_str()).unwrap_or("");
    let status = match event.get("type").and_then(|v| v.as_str()) {
        Some("checkout.session.completed") | Some("checkout.session.async_payment_succeeded")
            if event.pointer("/data/object/payment_status").and_then(|v| v.as_str()) == Some("paid") => Some("aprovado"),
        Some("checkout.session.async_payment_failed") => Some("recusado"),
        Some("checkout.session.expired") => Some("cancelado"),
        _ => None,
    };
    if let (Some(status), Some((tenant_id, tx_id, _))) = (status, find_tx(&state, "stripe", object_id).await?) {
        match payments::apply_status(&state.pool, &tenant_id, &tx_id, status, "webhook_stripe").await {
            Ok(_) | Err(AppError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(StatusCode::OK)
}

/// PagSeguro: o corpo nunca é fonte de verdade — sempre reconsulta a API.
pub async fn pagseguro_webhook(State(state): State<AppState>, Json(body): Json<Value>) -> Result<StatusCode, AppError> {
    let key = ["id", "reference_id"].iter().find_map(|k| body.get(*k).and_then(|v| v.as_str())).unwrap_or("");
    let Some((tenant_id, tx_id, external_id)) = find_tx(&state, "pagseguro", key).await? else {
        return Ok(StatusCode::OK);
    };
    let i = integrations::require(&state.pool, Some(&tenant_id), "pagseguro").await?;
    if i.mode != Mode::Real {
        return Ok(StatusCode::OK);
    }
    if let Some(status) = payments::fetch_status(&state, &tenant_id, &i, &external_id.unwrap_or_default()).await? {
        match payments::apply_status(&state.pool, &tenant_id, &tx_id, status, "webhook_pagseguro").await {
            Ok(_) | Err(AppError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(StatusCode::OK)
}

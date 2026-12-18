//! WhatsApp — plataforma oficial WhatsApp Business (Meta Cloud API) atrás de um
//! adaptador. Em modo `simulado` as mensagens são gravadas em
//! `whatsapp_messages` (visíveis no painel) e nada sai da máquina.
//!
//! "instance" continua sendo o identificador lógico já usado no sistema
//! (`tenants.whatsapp_instance` ou `motoboy-<id>`); no Meta Cloud todas
//! resolvem para o número oficial da loja (`phone_number_id`).
//!
//! Atenção (regra da Meta, modo real): texto livre só é entregue dentro da
//! janela de 24h após a última mensagem do cliente; fora dela é preciso
//! template aprovado (`config.template_name`).

use base64::Engine;
use serde_json::{json, Value};

use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};
use crate::state::AppState;

const CODE: &str = "whatsapp";

pub async fn tenant_of_instance(state: &AppState, instance: &str) -> Result<Option<String>, AppError> {
    let row: Option<(String,)> = if let Some(id) = instance.strip_prefix("motoboy-") {
        sqlx::query_as("SELECT tenant_id FROM motoboys WHERE id = $1").bind(id).fetch_optional(&state.pool).await?
    } else {
        sqlx::query_as("SELECT id FROM tenants WHERE whatsapp_instance = $1")
            .bind(instance)
            .fetch_optional(&state.pool)
            .await?
    };
    Ok(row.map(|r| r.0))
}

fn graph_base(i: &Integration) -> String {
    i.setting("base_url").unwrap_or_else(|| {
        format!("https://graph.facebook.com/{}", i.setting("graph_version").unwrap_or_else(|| "v21.0".to_string()))
    })
}

/// Fire-and-forget. Nunca bloqueia nem derruba quem chamou.
pub fn notify(state: &AppState, instance: &str, phone: &str, message: &str) {
    let (state, instance, phone, message) = (state.clone(), instance.to_string(), phone.to_string(), message.to_string());
    tokio::spawn(async move {
        notify_sequential(&state, &instance, &phone, &message).await;
    });
}

/// Aguarda o envio. `true` = aceito pelo provedor (ou registrado no simulador).
pub async fn notify_sequential(state: &AppState, instance: &str, phone: &str, message: &str) -> bool {
    match send(state, instance, phone, message).await {
        Ok(sent) => sent,
        Err(e) => {
            tracing::warn!("whatsapp send failed: {}", e.message());
            false
        }
    }
}

async fn send(state: &AppState, instance: &str, phone: &str, message: &str) -> Result<bool, AppError> {
    let phone = digits_only(phone);
    if phone.is_empty() {
        return Ok(false);
    }
    let Some(tenant_id) = tenant_of_instance(state, instance).await? else {
        tracing::warn!("whatsapp: nenhuma loja para a instância {instance}");
        return Ok(false);
    };
    let Some(i) = integrations::load(&state.pool, Some(&tenant_id), CODE).await? else {
        return Ok(false);
    };
    let (status, external_id, error) = if i.mode == Mode::Simulado {
        ("simulada", Some(integrations::short_code("wamid-SIM")), None)
    } else {
        match send_cloud(state, &tenant_id, &i, &phone, message).await {
            Ok(id) => ("enviada", Some(id), None),
            Err(e) => ("falhou", None, Some(e.message().to_string())),
        }
    };
    sqlx::query(
        "INSERT INTO whatsapp_messages (tenant_id, instance, direction, phone, body, status, mode, external_id, error) \
         VALUES ($1, $2, 'out', $3, $4, $5, $6, $7, $8)",
    )
    .bind(&tenant_id)
    .bind(instance)
    .bind(&phone)
    .bind(message)
    .bind(status)
    .bind(i.mode.as_str())
    .bind(external_id)
    .bind(error)
    .execute(&state.pool)
    .await?;
    Ok(status != "falhou")
}

async fn send_cloud(state: &AppState, tenant_id: &str, i: &Integration, phone: &str, message: &str) -> Result<String, AppError> {
    let phone_number_id = i.required_setting("phone_number_id")?;
    let body = match i.setting("template_name") {
        Some(name) => json!({ "messaging_product": "whatsapp", "to": phone, "type": "template", "template": {
            "name": name, "language": { "code": i.setting("template_language").unwrap_or_else(|| "pt_BR".to_string()) },
            "components": [{ "type": "body", "parameters": [{ "type": "text", "text": message }] }] } }),
        None => json!({ "messaging_product": "whatsapp", "to": phone, "type": "text", "text": { "body": message } }),
    };
    let request = state
        .http
        .post(format!("{}/{phone_number_id}/messages", graph_base(i)))
        .bearer_auth(i.secret("access_token")?)
        .json(&body);
    let out = integrations::call_json(&state.pool, Some(tenant_id), i, "messages", json!({ "to": phone }), request).await?;
    out.pointer("/messages/0/id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("Meta não devolveu o id da mensagem".to_string()))
}

/// Baixa mídia recebida (áudio) e devolve (base64, mimetype).
pub async fn download_media(state: &AppState, i: &Integration, media_id: &str) -> Result<(String, String), AppError> {
    let token = i.secret("access_token")?;
    let meta: Value = state
        .http
        .get(format!("{}/{media_id}", graph_base(i)))
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("mídia indisponível: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("mídia inválida: {e}")))?;
    let url = meta.get("url").and_then(|v| v.as_str()).ok_or_else(|| AppError::Internal("mídia sem URL".to_string()))?;
    let bytes = state
        .http
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("download de mídia falhou: {e}")))?
        .bytes()
        .await
        .map_err(|e| AppError::Internal(format!("download de mídia falhou: {e}")))?;
    let mime = meta.get("mime_type").and_then(|v| v.as_str()).unwrap_or("audio/ogg").to_string();
    Ok((base64::engine::general_purpose::STANDARD.encode(bytes), mime))
}

/// Áudio já convertido para base64 pelo adaptador do webhook.
pub fn extract_inline_media(message: &Value, mimetype_hint: Option<String>) -> Option<(String, String)> {
    let base64 = message.get("base64").and_then(|v| v.as_str())?.to_string();
    Some((base64, mimetype_hint.unwrap_or_else(|| "audio/ogg".to_string())))
}

/// Strip everything except digits, so phone numbers are always sent as
/// "digits only with country code".
pub fn digits_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn status_payload(instance: &str, mode: Option<Mode>, ready: bool, message: &str) -> Value {
    json!({
        "instance": { "instanceName": instance, "state": if ready { "open" } else { "close" } },
        "provider": "meta_cloud",
        "mode": mode.map(Mode::as_str),
        "message": message,
    })
}

pub async fn connection_status(state: &AppState, instance: &str) -> Result<Value, AppError> {
    let Some(tenant_id) = tenant_of_instance(state, instance).await? else {
        return Ok(status_payload(instance, None, false, "instância desconhecida"));
    };
    let Some(i) = integrations::load(&state.pool, Some(&tenant_id), CODE).await? else {
        return Ok(status_payload(instance, None, false, "WhatsApp desativado para esta loja"));
    };
    Ok(match i.mode {
        Mode::Simulado => status_payload(instance, Some(i.mode), true, "Modo simulado: as mensagens ficam registradas no painel e não são enviadas."),
        Mode::Real if i.setting("phone_number_id").is_some() && i.secret_opt("access_token").is_some() => {
            status_payload(instance, Some(i.mode), true, "Número oficial configurado (Meta Cloud API).")
        }
        Mode::Real => status_payload(instance, Some(i.mode), false, "Falta o phone_number_id e o token da Meta."),
    })
}

async fn set_store_enabled(state: &AppState, instance: &str, enabled: bool) -> Result<(), AppError> {
    // Motoboy usa o número oficial da loja: não liga/desliga a loja inteira.
    if instance.starts_with("motoboy-") {
        return Ok(());
    }
    let Some(tenant_id) = tenant_of_instance(state, instance).await? else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO tenant_integrations (tenant_id, code, enabled) VALUES ($1, 'whatsapp', $2) \
         ON CONFLICT (tenant_id, code) DO UPDATE SET enabled = EXCLUDED.enabled, updated_at = now()",
    )
    .bind(tenant_id)
    .bind(enabled)
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn connect(state: &AppState, instance: &str) -> Result<Value, AppError> {
    set_store_enabled(state, instance, true).await?;
    connection_status(state, instance).await
}

pub async fn logout(state: &AppState, instance: &str) -> Result<(), AppError> {
    set_store_enabled(state, instance, false).await
}

pub async fn teardown(state: &AppState, instance: &str) -> Result<(), AppError> {
    set_store_enabled(state, instance, false).await
}

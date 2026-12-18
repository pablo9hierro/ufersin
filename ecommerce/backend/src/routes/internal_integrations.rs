//! API interna (INTERNAL_API_KEY) usada pelo Super Admin da plataforma para
//! administrar as integrações globais. Segredos nunca são devolvidos.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};
use crate::routes::internal::InternalAuth;
use crate::state::AppState;

pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, AppError> {
    InternalAuth::check(&headers, &state)?;
    let rows: Vec<(String, String, String, bool, String, Value, Value, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>)> =
        sqlx::query_as(
            "SELECT code, name, category, enabled, mode, config, secrets, last_status, last_message, last_checked_at \
             FROM platform_integrations ORDER BY category, name",
        )
        .fetch_all(&state.pool)
        .await?;
    let tenants: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q) ORDER BY q.name), '[]'::jsonb) FROM ( \
           SELECT t.id, t.slug, t.name, t.status, \
             COALESCE((SELECT jsonb_object_agg(i.code, i.enabled) FROM tenant_integrations i WHERE i.tenant_id = t.id), '{}'::jsonb) AS integrations \
           FROM tenants t) q",
    )
    .fetch_one(&state.pool)
    .await?;
    let integrations: Vec<Value> = rows
        .into_iter()
        .map(|(code, name, category, enabled, mode, config, secrets, last_status, last_message, last_checked_at)| {
            let saved: Vec<String> = secrets.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            json!({ "code": code, "name": name, "category": category, "enabled": enabled, "mode": mode, "config": config,
                    "secrets_saved": saved, "last_status": last_status, "last_message": last_message, "last_checked_at": last_checked_at })
        })
        .collect();
    Ok(Json(json!({ "integrations": integrations, "tenants": tenants })))
}

#[derive(Debug, Deserialize)]
pub struct GlobalInput {
    pub enabled: bool,
    pub mode: String,
    #[serde(default)]
    pub config: Map<String, Value>,
    /// Texto = grava; `null` = apaga; vazio = mantém.
    #[serde(default)]
    pub secrets: Map<String, Value>,
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(code): Path<String>,
    Json(body): Json<GlobalInput>,
) -> Result<Json<Value>, AppError> {
    InternalAuth::check(&headers, &state)?;
    if !matches!(body.mode.as_str(), "simulado" | "real") {
        return Err(AppError::BadRequest("mode deve ser simulado ou real".to_string()));
    }
    if let Some(url) = body.config.get("base_url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(AppError::BadRequest("base_url precisa começar com http(s)://".to_string()));
        }
    }
    let removed: Vec<String> = body.secrets.iter().filter(|(_, v)| v.is_null()).map(|(k, _)| k.clone()).collect();
    let set: Map<String, Value> = body
        .secrets
        .into_iter()
        .filter(|(_, v)| v.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false))
        .collect();
    let updated = sqlx::query(
        "UPDATE platform_integrations SET enabled = $2, mode = $3, config = $4, secrets = (secrets || $5) - $6::text[], \
         last_status = NULL, last_message = NULL, updated_at = now() WHERE code = $1",
    )
    .bind(&code)
    .bind(body.enabled)
    .bind(&body.mode)
    .bind(Value::Object(body.config))
    .bind(Value::Object(set))
    .bind(&removed)
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("integração desconhecida".to_string()));
    }
    list(State(state), headers).await
}

#[derive(Debug, Deserialize)]
pub struct TenantToggle {
    pub enabled: bool,
}

pub async fn set_tenant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((code, tenant_id)): Path<(String, String)>,
    Json(body): Json<TenantToggle>,
) -> Result<Json<Value>, AppError> {
    InternalAuth::check(&headers, &state)?;
    let done = sqlx::query(
        "INSERT INTO tenant_integrations (tenant_id, code, enabled) \
         SELECT t.id, p.code, $3 FROM tenants t, platform_integrations p WHERE t.id = $1 AND p.code = $2 \
         ON CONFLICT (tenant_id, code) DO UPDATE SET enabled = $3, updated_at = now()",
    )
    .bind(&tenant_id)
    .bind(&code)
    .bind(body.enabled)
    .execute(&state.pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("loja ou integração não encontrada".to_string()));
    }
    list(State(state), headers).await
}

/// Teste de conexão: no simulado confirma o simulador; no real faz uma chamada
/// de leitura autenticada no provedor.
async fn probe(state: &AppState, i: &Integration) -> Result<String, AppError> {
    if i.mode == Mode::Simulado {
        return Ok("Simulador local ativo — nenhuma chamada externa é feita.".to_string());
    }
    let setting_or = |k: &str, d: &str| i.setting(k).unwrap_or_else(|| d.to_string());
    let request = match i.code.as_str() {
        "stripe" => state.http.get("https://api.stripe.com/v1/balance").bearer_auth(i.secret("secret_key")?),
        "mercadopago" => state.http.get("https://api.mercadopago.com/users/me").bearer_auth(i.secret("access_token")?),
        "pagseguro" => {
            let base = if i.setting("sandbox").as_deref() == Some("false") { "https://api.pagseguro.com" } else { "https://sandbox.api.pagseguro.com" };
            state.http.get(format!("{base}/public-keys/card")).bearer_auth(i.secret("token")?)
        }
        "melhorenvio" => {
            let base = if i.setting("sandbox").as_deref() == Some("false") { "https://melhorenvio.com.br" } else { "https://sandbox.melhorenvio.com.br" };
            state.http.get(format!("{}/api/v2/me", setting_or("base_url", base)))
                .bearer_auth(i.secret("access_token")?)
                .header("Accept", "application/json")
                .header("User-Agent", i.required_setting("user_agent")?)
        }
        "whatsapp" => {
            let base = setting_or("base_url", &format!("https://graph.facebook.com/{}", setting_or("graph_version", "v21.0")));
            state.http.get(format!("{base}/{}", i.required_setting("phone_number_id")?)).bearer_auth(i.secret("access_token")?)
        }
        "99food" => {
            let base = setting_or("base_url", "https://openapi.didi-food.com");
            state.http.get(format!("{base}/v1/auth/authtoken/get")).query(&[
                ("app_id", i.required_setting("app_id")?),
                ("app_secret", i.secret("app_secret")?),
                ("app_shop_id", i.required_setting("app_shop_id")?),
            ])
        }
        "ia" => {
            let provider = setting_or("provider", "anthropic");
            if provider == "anthropic" {
                state.http.get("https://api.anthropic.com/v1/models").header("x-api-key", i.secret("api_key")?).header("anthropic-version", "2023-06-01")
            } else {
                let mut r = state.http.get(format!("{}/models", i.required_setting("base_url")?.trim_end_matches('/')));
                if let Some(k) = i.secret_opt("api_key") {
                    r = r.bearer_auth(k);
                }
                r
            }
        }
        "99entrega" => {
            return Err(AppError::BadRequest(
                "A 99Entrega não publica API aberta: peça o contrato de integração no Portal Empresas da 99 e use o modo simulado até lá.".to_string(),
            ))
        }
        other => return Err(AppError::BadRequest(format!("sem teste para {other}"))),
    };
    let body = integrations::call_json(&state.pool, None, i, "teste_conexao", json!({}), request).await?;
    if i.code == "99food" && body.get("errno").and_then(|v| v.as_i64()) != Some(0) {
        return Err(AppError::BadRequest(format!("99Food: {}", body.get("errmsg").and_then(|v| v.as_str()).unwrap_or("erro"))));
    }
    Ok("Conexão confirmada pelo provedor.".to_string())
}

pub async fn test(State(state): State<AppState>, headers: HeaderMap, Path(code): Path<String>) -> Result<Json<Value>, AppError> {
    InternalAuth::check(&headers, &state)?;
    let i = integrations::require(&state.pool, None, &code).await?;
    let (ok, message) = match probe(&state, &i).await {
        Ok(m) => (true, m),
        Err(e) => (false, e.message().to_string()),
    };
    if i.mode == Mode::Simulado {
        integrations::log(&state.pool, None, &i, "out", "teste_conexao", json!({}), Ok(&json!({ "simulado": true }))).await;
    }
    sqlx::query("UPDATE platform_integrations SET last_status = $2, last_message = $3, last_checked_at = now() WHERE code = $1")
        .bind(&code)
        .bind(if !ok { "erro" } else if i.mode == Mode::Simulado { "simulado" } else { "conectado" })
        .bind(&message)
        .execute(&state.pool)
        .await?;
    Ok(Json(json!({ "ok": ok, "mode": i.mode, "message": message })))
}

#[derive(Debug, Deserialize)]
pub struct LogQuery {
    pub code: Option<String>,
}

pub async fn logs(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<LogQuery>) -> Result<Json<Value>, AppError> {
    InternalAuth::check(&headers, &state)?;
    let out: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM ( \
           SELECT l.id, l.code, l.direction, l.operation, l.mode, l.ok, l.request, l.response, l.error, l.created_at, t.slug AS tenant_slug \
           FROM integration_logs l LEFT JOIN tenants t ON t.id = l.tenant_id \
           WHERE $1::text IS NULL OR l.code = $1 ORDER BY l.created_at DESC LIMIT 100) q",
    )
    .bind(q.code.filter(|c| !c.is_empty()))
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(out))
}

//! Super Admin → integrações globais. A plataforma só autentica o dono
//! (AuthSuperadmin) e repassa ao motor pela chave interna; segredos são
//! guardados no motor e nunca voltam para o navegador.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use serde_json::Value;

use crate::auth::AuthSuperadmin;
use crate::error::AppError;
use crate::state::AppState;

fn safe_segment(s: &str) -> Result<&str, AppError> {
    if !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(s)
    } else {
        Err(AppError::BadRequest("identificador inválido".to_string()))
    }
}

async fn engine(state: &AppState, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Json<Value>, AppError> {
    if state.ecommerce_internal_url.is_empty() || state.ecommerce_internal_key.is_empty() {
        return Err(AppError::Internal("motor de e-commerce não configurado (ECOMMERCE_INTERNAL_URL/KEY)".to_string()));
    }
    let url = format!("{}/internal/{path}", state.ecommerce_internal_url.trim_end_matches('/'));
    let mut request = state.http.request(method, url).header("x-internal-key", state.ecommerce_internal_key.as_str());
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("motor de e-commerce indisponível: {e}")))?;
    let status = response.status();
    let value: Value = response.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(Json(value));
    }
    let message = value.get("error").and_then(|v| v.as_str()).unwrap_or("falha no motor de e-commerce").to_string();
    Err(match status.as_u16() {
        404 => AppError::NotFound(message),
        400..=499 => AppError::BadRequest(message),
        _ => AppError::Internal(message),
    })
}

pub async fn list(State(state): State<AppState>, AuthSuperadmin(_): AuthSuperadmin) -> Result<Json<Value>, AppError> {
    engine(&state, reqwest::Method::GET, "integrations", None).await
}

pub async fn update(
    State(state): State<AppState>,
    AuthSuperadmin(_): AuthSuperadmin,
    Path(code): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    engine(&state, reqwest::Method::PUT, &format!("integrations/{}", safe_segment(&code)?), Some(body)).await
}

pub async fn test(State(state): State<AppState>, AuthSuperadmin(_): AuthSuperadmin, Path(code): Path<String>) -> Result<Json<Value>, AppError> {
    engine(&state, reqwest::Method::POST, &format!("integrations/{}/test", safe_segment(&code)?), None).await
}

pub async fn set_tenant(
    State(state): State<AppState>,
    AuthSuperadmin(_): AuthSuperadmin,
    Path((code, tenant_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let path = format!("integrations/{}/tenants/{}", safe_segment(&code)?, safe_segment(&tenant_id)?);
    engine(&state, reqwest::Method::PUT, &path, Some(body)).await
}

pub async fn logs(
    State(state): State<AppState>,
    AuthSuperadmin(_): AuthSuperadmin,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let path = match q.get("code").filter(|c| !c.is_empty()) {
        Some(c) => format!("integrations-logs?code={}", safe_segment(c)?),
        None => "integrations-logs".to_string(),
    };
    engine(&state, reqwest::Method::GET, &path, None).await
}

//! Hub de integrações externas. Cada integração tem uma configuração GLOBAL
//! (Super Admin, tabela `platform_integrations`) e uma por loja
//! (`tenant_integrations`). O modo é sempre explícito:
//!
//! - `simulado`: nada sai da máquina; o fluxo inteiro roda e persiste no banco.
//! - `real`: chama a API oficial com as credenciais configuradas. Sem
//!   credencial a operação FALHA com mensagem clara — nunca cai pro simulado
//!   em silêncio.

pub mod food99;
pub mod melhorenvio;
pub mod payments;

use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::PgPool;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Simulado,
    Real,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Simulado => "simulado",
            Mode::Real => "real",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Integration {
    pub code: String,
    pub mode: Mode,
    pub config: Map<String, Value>,
    pub secrets: Map<String, Value>,
}

impl Integration {
    pub fn setting(&self, key: &str) -> Option<String> {
        non_empty(self.config.get(key))
    }

    pub fn secret_opt(&self, key: &str) -> Option<String> {
        non_empty(self.secrets.get(key))
    }

    pub fn secret(&self, key: &str) -> Result<String, AppError> {
        self.secret_opt(key).ok_or_else(|| {
            AppError::BadRequest(format!(
                "credencial \"{key}\" de {} não configurada — preencha em Integrações ou volte para o modo simulado",
                self.code
            ))
        })
    }

    pub fn required_setting(&self, key: &str) -> Result<String, AppError> {
        self.setting(key)
            .ok_or_else(|| AppError::BadRequest(format!("configuração \"{key}\" de {} não preenchida", self.code)))
    }
}

fn non_empty(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn merge(base: Value, over: Value) -> Map<String, Value> {
    let mut out = base.as_object().cloned().unwrap_or_default();
    if let Some(o) = over.as_object() {
        for (k, v) in o {
            if non_empty(Some(v)).is_some() {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// `None` = integração desligada (globalmente ou para esta loja).
pub async fn load(pool: &PgPool, tenant_id: Option<&str>, code: &str) -> Result<Option<Integration>, AppError> {
    let global: Option<(bool, String, Value, Value)> =
        sqlx::query_as("SELECT enabled, mode, config, secrets FROM platform_integrations WHERE code = $1")
            .bind(code)
            .fetch_optional(pool)
            .await?;
    let Some((enabled, mode, config, secrets)) = global else {
        return Ok(None);
    };
    if !enabled {
        return Ok(None);
    }
    let mut tenant_config = Value::Null;
    let mut tenant_secrets = Value::Null;
    if let Some(tid) = tenant_id {
        let row: Option<(bool, Value, Value)> = sqlx::query_as(
            "SELECT enabled, config, secrets FROM tenant_integrations WHERE tenant_id = $1 AND code = $2",
        )
        .bind(tid)
        .bind(code)
        .fetch_optional(pool)
        .await?;
        if let Some((tenant_enabled, c, s)) = row {
            if !tenant_enabled {
                return Ok(None);
            }
            tenant_config = c;
            tenant_secrets = s;
        }
    }
    Ok(Some(Integration {
        code: code.to_string(),
        mode: if mode == "real" { Mode::Real } else { Mode::Simulado },
        config: merge(config, tenant_config),
        secrets: merge(secrets, tenant_secrets),
    }))
}

pub async fn require(pool: &PgPool, tenant_id: Option<&str>, code: &str) -> Result<Integration, AppError> {
    load(pool, tenant_id, code).await?.ok_or_else(|| {
        AppError::Forbidden(format!("integração \"{code}\" está desativada para esta loja"))
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn log(
    pool: &PgPool,
    tenant_id: Option<&str>,
    integration: &Integration,
    direction: &str,
    operation: &str,
    request: Value,
    outcome: Result<&Value, &str>,
) {
    let (ok, response, error) = match outcome {
        Ok(v) => (true, Some(v.clone()), None),
        Err(e) => (false, None, Some(e.to_string())),
    };
    if let Err(e) = sqlx::query(
        "INSERT INTO integration_logs (tenant_id, code, direction, operation, mode, ok, request, response, error) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(tenant_id)
    .bind(&integration.code)
    .bind(direction)
    .bind(operation)
    .bind(integration.mode.as_str())
    .bind(ok)
    .bind(redact(request))
    .bind(response.map(redact))
    .bind(error)
    .execute(pool)
    .await
    {
        tracing::warn!("integration log failed: {e}");
    }
}

/// Nunca grava segredo em log.
pub fn redact(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| {
                    let lower = k.to_ascii_lowercase();
                    if ["token", "secret", "password", "authorization", "senha"].iter().any(|s| lower.contains(s)) {
                        (k, Value::String("***".to_string()))
                    } else {
                        (k, redact(v))
                    }
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(redact).collect()),
        other => other,
    }
}

/// Executa uma chamada HTTP real, registra no log e devolve o JSON.
pub async fn call_json(
    pool: &PgPool,
    tenant_id: Option<&str>,
    integration: &Integration,
    operation: &str,
    request_summary: Value,
    request: reqwest::RequestBuilder,
) -> Result<Value, AppError> {
    let outcome: Result<Value, String> = async {
        let resp = request.send().await.map_err(|e| format!("sem conexão com o provedor: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.chars().take(500).collect()));
        if status.is_success() {
            Ok(body)
        } else {
            Err(format!("HTTP {status}: {}", body.to_string().chars().take(500).collect::<String>()))
        }
    }
    .await;
    match outcome {
        Ok(body) => {
            log(pool, tenant_id, integration, "out", operation, request_summary, Ok(&body)).await;
            Ok(body)
        }
        Err(e) => {
            log(pool, tenant_id, integration, "out", operation, request_summary, Err(&e)).await;
            Err(AppError::BadRequest(format!("{}: {e}", integration.code)))
        }
    }
}

pub fn short_code(prefix: &str) -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!("{prefix}-{}", &id[..12])
}

/// Distância em km (Haversine) — usada pelos simuladores de entrega.
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lon1, lat2, lon2) = (a.0.to_radians(), a.1.to_radians(), b.0.to_radians(), b.1.to_radians());
    let h = ((lat2 - lat1) / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    6371.0 * 2.0 * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn redact_hides_secrets_recursively() {
        let out = redact(json!({"access_token": "abc", "nested": {"client_secret": "x", "ok": 1}}));
        assert_eq!(out["access_token"], "***");
        assert_eq!(out["nested"]["client_secret"], "***");
        assert_eq!(out["nested"]["ok"], 1);
    }

    #[test]
    fn tenant_values_override_global_only_when_filled() {
        let m = merge(json!({"a": "global", "b": "global"}), json!({"a": "loja", "b": ""}));
        assert_eq!(m["a"], "loja");
        assert_eq!(m["b"], "global");
    }

    #[test]
    fn haversine_same_point_is_zero() {
        assert!(distance_km((-7.1, -34.8), (-7.1, -34.8)) < 0.001);
    }
}

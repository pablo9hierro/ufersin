//! Melhor Envio: cotação, carrinho, compra, etiqueta, rastreio e cancelamento.
//!
//! Modo real segue a API v2 pública (`/api/v2/me/...`), host de produção ou
//! sandbox (`config.sandbox = true`). A API exige `User-Agent` com um contato:
//! preencha `config.user_agent` no Super Admin. Modo real não foi validado
//! sem token. Modo simulado calcula serviços/prazos locais e gera etiqueta
//! local claramente marcada como sem valor postal.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub width_cm: f64,
    pub height_cm: f64,
    pub length_cm: f64,
    pub weight_kg: f64,
    #[serde(default)]
    pub insurance_value: f64,
}

impl Package {
    pub fn validate(&self) -> Result<(), AppError> {
        let dims = [self.width_cm, self.height_cm, self.length_cm, self.weight_kg];
        if dims.iter().any(|d| !d.is_finite() || *d <= 0.0) {
            return Err(AppError::BadRequest("peso e dimensões precisam ser maiores que zero".to_string()));
        }
        if self.weight_kg > 30.0 || dims[..3].iter().any(|d| *d > 150.0) {
            return Err(AppError::BadRequest("pacote acima do limite (30 kg / 150 cm)".to_string()));
        }
        Ok(())
    }

    /// Peso taxado: o maior entre o real e o cubado (fator 6000).
    pub fn billable_weight(&self) -> f64 {
        self.weight_kg.max(self.width_cm * self.height_cm * self.length_cm / 6000.0)
    }
}

pub fn cep(raw: &str) -> Result<String, AppError> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.len() == 8 {
        Ok(digits)
    } else {
        Err(AppError::BadRequest(format!("CEP inválido: \"{raw}\"")))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceQuote {
    pub service_id: String,
    pub service_name: String,
    pub carrier: String,
    pub price: f64,
    pub delivery_days: i32,
}

pub fn simulated_quotes(from: &str, to: &str, p: &Package) -> Vec<ServiceQuote> {
    let region = |c: &str| c.chars().next().and_then(|d| d.to_digit(10)).unwrap_or(0) as f64;
    let distance = (region(from) - region(to)).abs();
    let w = p.billable_weight();
    [("1", "PAC", "Correios", 18.0, 3.2, 1.8, 5), ("2", "SEDEX", "Correios", 27.0, 5.1, 3.9, 1), ("3", ".Package", "Jadlog", 16.5, 2.9, 2.1, 4), ("4", ".Com", "Jadlog", 24.0, 4.4, 3.0, 2)]
        .into_iter()
        .map(|(id, name, carrier, base, per_kg, per_region, days)| ServiceQuote {
            service_id: id.to_string(),
            service_name: name.to_string(),
            carrier: carrier.to_string(),
            price: ((base + per_kg * w + per_region * distance + p.insurance_value * 0.01) * 100.0).round() / 100.0,
            delivery_days: days + distance as i32,
        })
        .collect()
}

fn base_url(i: &Integration) -> String {
    if let Some(url) = i.setting("base_url") {
        return url.trim_end_matches('/').to_string();
    }
    if i.setting("sandbox").as_deref() == Some("false") {
        "https://melhorenvio.com.br".to_string()
    } else {
        "https://sandbox.melhorenvio.com.br".to_string()
    }
}

async fn post(state: &AppState, tenant_id: &str, i: &Integration, path: &str, body: Value) -> Result<Value, AppError> {
    let request = state
        .http
        .post(format!("{}/api/v2/me/{path}", base_url(i)))
        .bearer_auth(i.secret("access_token")?)
        .header("Accept", "application/json")
        .header("User-Agent", i.required_setting("user_agent")?)
        .json(&body);
    integrations::call_json(&state.pool, Some(tenant_id), i, path, body, request).await
}

async fn sim_log(state: &AppState, tenant_id: &str, i: &Integration, op: &str, req: Value, resp: &Value) {
    integrations::log(&state.pool, Some(tenant_id), i, "out", op, req, Ok(resp)).await;
}

pub async fn quote(state: &AppState, tenant_id: &str, i: &Integration, from: &str, to: &str, p: &Package) -> Result<Vec<ServiceQuote>, AppError> {
    p.validate()?;
    let (from, to) = (cep(from)?, cep(to)?);
    if i.mode == Mode::Simulado {
        let quotes = simulated_quotes(&from, &to, p);
        sim_log(state, tenant_id, i, "shipment/calculate", json!({ "de": from, "para": to }), &json!(quotes)).await;
        return Ok(quotes);
    }
    let body = json!({
        "from": { "postal_code": from }, "to": { "postal_code": to },
        "products": [{ "id": "pacote", "width": p.width_cm, "height": p.height_cm, "length": p.length_cm,
                       "weight": p.weight_kg, "insurance_value": p.insurance_value, "quantity": 1 }]
    });
    let out = post(state, tenant_id, i, "shipment/calculate", body).await?;
    let list = out.as_array().cloned().unwrap_or_else(|| vec![out]);
    Ok(list
        .into_iter()
        .filter(|s| s.get("error").is_none())
        .filter_map(|s| {
            Some(ServiceQuote {
                service_id: s.get("id")?.to_string().trim_matches('"').to_string(),
                service_name: s.get("name")?.as_str()?.to_string(),
                carrier: s.pointer("/company/name")?.as_str()?.to_string(),
                price: s.get("price")?.as_str().and_then(|v| v.parse().ok()).or_else(|| s.get("price")?.as_f64())?,
                delivery_days: s.get("delivery_time")?.as_i64()? as i32,
            })
        })
        .collect())
}

pub struct CartResult {
    pub external_id: String,
    pub price: f64,
}

pub async fn add_to_cart(state: &AppState, tenant_id: &str, i: &Integration, service: &ServiceQuote, sender: &Value, recipient: &Value, p: &Package) -> Result<CartResult, AppError> {
    if i.mode == Mode::Simulado {
        let id = integrations::short_code("ME-SIM");
        sim_log(state, tenant_id, i, "cart", json!({ "servico": service.service_id }), &json!({ "id": id })).await;
        return Ok(CartResult { external_id: id, price: service.price });
    }
    let body = json!({
        "service": service.service_id.parse::<i64>().unwrap_or(0),
        "from": sender, "to": recipient,
        "products": [{ "name": "Pedido", "quantity": 1, "unitary_value": p.insurance_value.max(1.0) }],
        "volumes": [{ "width": p.width_cm, "height": p.height_cm, "length": p.length_cm, "weight": p.weight_kg }],
        "options": { "insurance_value": p.insurance_value, "non_commercial": true }
    });
    let out = post(state, tenant_id, i, "cart", body).await?;
    Ok(CartResult {
        external_id: out.get("id").and_then(|v| v.as_str()).ok_or_else(|| AppError::BadRequest("Melhor Envio não devolveu o id do envio".to_string()))?.to_string(),
        price: out.get("price").and_then(|v| v.as_f64()).unwrap_or(service.price),
    })
}

/// Compra o frete (saldo da carteira Melhor Envio no modo real).
pub async fn checkout(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str) -> Result<(), AppError> {
    if i.mode == Mode::Simulado {
        sim_log(state, tenant_id, i, "shipment/checkout", json!({ "orders": [external_id] }), &json!({ "pago": true })).await;
        return Ok(());
    }
    post(state, tenant_id, i, "shipment/checkout", json!({ "orders": [external_id] })).await.map(|_| ())
}

pub struct Label {
    pub url: String,
    pub tracking_code: Option<String>,
}

pub async fn generate_label(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str, local_label_url: &str) -> Result<Label, AppError> {
    if i.mode == Mode::Simulado {
        let tracking = format!("BR{}SIM", &uuid::Uuid::new_v4().simple().to_string()[..9].to_uppercase());
        sim_log(state, tenant_id, i, "shipment/generate", json!({ "orders": [external_id] }), &json!({ "tracking": tracking })).await;
        return Ok(Label { url: local_label_url.to_string(), tracking_code: Some(tracking) });
    }
    post(state, tenant_id, i, "shipment/generate", json!({ "orders": [external_id] })).await?;
    let print = post(state, tenant_id, i, "shipment/print", json!({ "mode": "private", "orders": [external_id] })).await?;
    let url = print.get("url").and_then(|v| v.as_str()).ok_or_else(|| AppError::BadRequest("etiqueta sem URL".to_string()))?.to_string();
    Ok(Label { url, tracking_code: None })
}

/// Devolve (status local, código de rastreio) consultando o provedor real.
pub async fn tracking(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str) -> Result<(Option<&'static str>, Option<String>), AppError> {
    let out = post(state, tenant_id, i, "shipment/tracking", json!({ "orders": [external_id] })).await?;
    let entry = out.get(external_id).cloned().unwrap_or(Value::Null);
    let status = match entry.get("status").and_then(|v| v.as_str()) {
        Some("released") => Some("etiqueta_gerada"),
        Some("posted") => Some("postado"),
        Some("delivered") => Some("entregue"),
        Some("canceled") => Some("cancelado"),
        _ => None,
    };
    Ok((status, entry.get("tracking").and_then(|v| v.as_str()).map(str::to_string)))
}

pub async fn cancel(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str) -> Result<(), AppError> {
    if i.mode == Mode::Simulado {
        sim_log(state, tenant_id, i, "shipment/cancel", json!({ "id": external_id }), &json!({ "cancelado": true })).await;
        return Ok(());
    }
    post(state, tenant_id, i, "shipment/cancel", json!({ "order": { "id": external_id, "reason_id": "2", "description": "Cancelado pela loja" } }))
        .await
        .map(|_| ())
}

pub fn next_simulated_status(current: &str) -> Option<&'static str> {
    match current {
        "etiqueta_gerada" => Some("postado"),
        "postado" => Some("em_transito"),
        "em_transito" => Some("entregue"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg() -> Package {
        Package { width_cm: 20.0, height_cm: 10.0, length_cm: 30.0, weight_kg: 0.5, insurance_value: 0.0 }
    }

    #[test]
    fn cubed_weight_wins_when_larger() {
        assert!((pkg().billable_weight() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn farther_region_costs_more() {
        let near = simulated_quotes("58000000", "58100000", &pkg());
        let far = simulated_quotes("58000000", "90000000", &pkg());
        assert!(far[0].price > near[0].price);
        assert!(far[0].delivery_days > near[0].delivery_days);
    }

    #[test]
    fn cep_is_validated() {
        assert_eq!(cep("58.000-000").unwrap(), "58000000");
        assert!(cep("123").is_err());
    }
}

//! Pagamentos multi-provedor (Mercado Pago, PagSeguro/PagBank, Stripe) com um
//! modelo único em `payment_transactions`. O mesmo `apply_status` é usado pelo
//! webhook real e pelo simulador, então a regra de negócio (marcar pedido pago,
//! baixar estoque, estornar) é idêntica nos dois modos.
//!
//! Modo real implementado conforme as APIs públicas de cada provedor, sem
//! validação com credenciais reais. Maquininha (`pos`) via servidor só existe
//! para o Mercado Pago Point (módulo próprio já existente); o PlugPag do
//! PagSeguro é SDK Android e não roda no backend.

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use sqlx::PgPool;

use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};
use crate::orders_common;
use crate::state::AppState;
use crate::tenant;

pub const PROVIDERS: [&str; 3] = ["mercadopago", "pagseguro", "stripe"];
pub const METHODS: [&str; 5] = ["pix", "credito", "debito", "link", "pos"];

pub struct ChargeRequest<'a> {
    pub tx_id: &'a str,
    pub method: &'a str,
    pub amount: f64,
    pub description: &'a str,
    pub payer_name: &'a str,
    pub payer_email: Option<&'a str>,
    pub payer_document: Option<&'a str>,
    pub return_url: &'a str,
}

#[derive(Debug, Default)]
pub struct Charge {
    pub external_id: String,
    pub checkout_url: Option<String>,
    pub pix_copia_cola: Option<String>,
}

pub fn cents(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

fn pagseguro_base(i: &Integration) -> String {
    if i.setting("sandbox").as_deref() == Some("false") {
        "https://api.pagseguro.com".to_string()
    } else {
        "https://sandbox.api.pagseguro.com".to_string()
    }
}

fn str_at(v: &Value, pointer: &str) -> Option<String> {
    v.pointer(pointer).and_then(|x| match x {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn missing(what: &str) -> AppError {
    AppError::BadRequest(format!("provedor não devolveu {what}"))
}

pub async fn create_charge(state: &AppState, tenant_id: &str, i: &Integration, r: &ChargeRequest<'_>) -> Result<Charge, AppError> {
    let summary = json!({ "transacao": r.tx_id, "metodo": r.method, "valor": r.amount });
    if i.mode == Mode::Simulado {
        let external_id = integrations::short_code(&format!("{}-SIM", i.code));
        let charge = Charge {
            pix_copia_cola: (r.method == "pix").then(|| format!("PIX-SIMULADO-NAO-PAGAVEL:{external_id}:{:.2}", r.amount)),
            checkout_url: None,
            external_id,
        };
        integrations::log(&state.pool, Some(tenant_id), i, "out", "criar_cobranca", summary, Ok(&json!({ "id": charge.external_id, "simulado": true }))).await;
        return Ok(charge);
    }
    if r.method == "pos" {
        return Err(AppError::BadRequest(
            "maquininha em modo real: use Mercado Pago Point (menu Maquininha). PagSeguro PlugPag exige o app Android com o SDK oficial.".to_string(),
        ));
    }
    match i.code.as_str() {
        "stripe" => {
            let kind = if r.method == "pix" { "pix" } else { "card" };
            let amount = cents(r.amount).to_string();
            let form: Vec<(&str, &str)> = vec![
                ("mode", "payment"),
                ("payment_method_types[0]", kind),
                ("line_items[0][quantity]", "1"),
                ("line_items[0][price_data][currency]", "brl"),
                ("line_items[0][price_data][unit_amount]", &amount),
                ("line_items[0][price_data][product_data][name]", r.description),
                ("client_reference_id", r.tx_id),
                ("success_url", r.return_url),
                ("cancel_url", r.return_url),
            ];
            let req = state
                .http
                .post("https://api.stripe.com/v1/checkout/sessions")
                .bearer_auth(i.secret("secret_key")?)
                .header("Idempotency-Key", r.tx_id)
                .form(&form);
            let out = integrations::call_json(&state.pool, Some(tenant_id), i, "checkout/sessions", summary, req).await?;
            Ok(Charge {
                external_id: str_at(&out, "/id").ok_or_else(|| missing("id"))?,
                checkout_url: str_at(&out, "/url"),
                pix_copia_cola: None,
            })
        }
        "pagseguro" => {
            let base = pagseguro_base(i);
            let item = json!({ "reference_id": r.tx_id, "name": r.description, "quantity": 1, "unit_amount": cents(r.amount) });
            let (path, body) = if r.method == "pix" {
                let email = r.payer_email.ok_or_else(|| AppError::BadRequest("PagSeguro exige e-mail do pagador".to_string()))?;
                let doc = r.payer_document.ok_or_else(|| AppError::BadRequest("PagSeguro exige CPF/CNPJ do pagador".to_string()))?;
                ("orders", json!({
                    "reference_id": r.tx_id,
                    "customer": { "name": r.payer_name, "email": email, "tax_id": doc },
                    "items": [item],
                    "qr_codes": [{ "amount": { "value": cents(r.amount) } }]
                }))
            } else {
                let types: Vec<Value> = match r.method {
                    "credito" => vec![json!({ "type": "CREDIT_CARD" })],
                    "debito" => vec![json!({ "type": "DEBIT_CARD" })],
                    _ => vec![json!({ "type": "CREDIT_CARD" }), json!({ "type": "DEBIT_CARD" }), json!({ "type": "PIX" })],
                };
                ("checkouts", json!({ "reference_id": r.tx_id, "items": [item], "payment_methods": types, "redirect_url": r.return_url }))
            };
            let req = state
                .http
                .post(format!("{base}/{path}"))
                .bearer_auth(i.secret("token")?)
                .header("x-idempotency-key", r.tx_id)
                .json(&body);
            let out = integrations::call_json(&state.pool, Some(tenant_id), i, path, summary, req).await?;
            let pay_link = out
                .get("links")
                .and_then(|l| l.as_array())
                .and_then(|l| l.iter().find(|x| x.get("rel").and_then(|v| v.as_str()) == Some("PAY")))
                .and_then(|x| str_at(x, "/href"));
            Ok(Charge {
                external_id: str_at(&out, "/id").ok_or_else(|| missing("id"))?,
                checkout_url: pay_link,
                pix_copia_cola: str_at(&out, "/qr_codes/0/text"),
            })
        }
        "mercadopago" => {
            let token = i.secret("access_token")?;
            if r.method == "pix" {
                let email = r.payer_email.ok_or_else(|| AppError::BadRequest("Mercado Pago exige e-mail do pagador".to_string()))?;
                let body = json!({ "transaction_amount": r.amount, "payment_method_id": "pix", "description": r.description,
                                   "external_reference": r.tx_id, "payer": { "email": email } });
                let req = state.http.post("https://api.mercadopago.com/v1/payments").bearer_auth(token).header("X-Idempotency-Key", r.tx_id).json(&body);
                let out = integrations::call_json(&state.pool, Some(tenant_id), i, "v1/payments", summary, req).await?;
                Ok(Charge {
                    external_id: str_at(&out, "/id").ok_or_else(|| missing("id"))?,
                    pix_copia_cola: str_at(&out, "/point_of_interaction/transaction_data/qr_code"),
                    checkout_url: str_at(&out, "/point_of_interaction/transaction_data/ticket_url"),
                })
            } else {
                let body = json!({ "external_reference": r.tx_id,
                    "items": [{ "title": r.description, "quantity": 1, "currency_id": "BRL", "unit_price": r.amount }],
                    "back_urls": { "success": r.return_url, "failure": r.return_url } });
                let req = state.http.post("https://api.mercadopago.com/checkout/preferences").bearer_auth(token).json(&body);
                let out = integrations::call_json(&state.pool, Some(tenant_id), i, "checkout/preferences", summary, req).await?;
                Ok(Charge {
                    external_id: str_at(&out, "/id").ok_or_else(|| missing("id"))?,
                    checkout_url: str_at(&out, "/init_point"),
                    pix_copia_cola: None,
                })
            }
        }
        other => Err(AppError::BadRequest(format!("provedor de pagamento desconhecido: {other}"))),
    }
}

/// Estorno (aprovado) ou cancelamento (pendente) no provedor.
pub async fn reverse(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str, amount: f64, refund: bool) -> Result<(), AppError> {
    let op = if refund { "estorno" } else { "cancelamento" };
    let summary = json!({ "id": external_id, "valor": amount });
    if i.mode == Mode::Simulado {
        integrations::log(&state.pool, Some(tenant_id), i, "out", op, summary, Ok(&json!({ "ok": true, "simulado": true }))).await;
        return Ok(());
    }
    let request = match i.code.as_str() {
        "stripe" => {
            let key = i.secret("secret_key")?;
            if refund {
                let get = state.http.get(format!("https://api.stripe.com/v1/checkout/sessions/{external_id}")).bearer_auth(&key);
                let session = integrations::call_json(&state.pool, Some(tenant_id), i, "checkout/sessions/get", summary.clone(), get).await?;
                let intent = str_at(&session, "/payment_intent").ok_or_else(|| missing("payment_intent"))?;
                state.http.post("https://api.stripe.com/v1/refunds").bearer_auth(key).form(&[("payment_intent", intent)])
            } else {
                state.http.post(format!("https://api.stripe.com/v1/checkout/sessions/{external_id}/expire")).bearer_auth(key)
            }
        }
        "pagseguro" => {
            let base = pagseguro_base(i);
            let token = i.secret("token")?;
            let get = state.http.get(format!("{base}/orders/{external_id}")).bearer_auth(&token);
            let order = integrations::call_json(&state.pool, Some(tenant_id), i, "orders/get", summary.clone(), get).await?;
            let charge = str_at(&order, "/charges/0/id").ok_or_else(|| {
                AppError::BadRequest("cobrança ainda sem pagamento no PagSeguro — não há o que cancelar".to_string())
            })?;
            state.http.post(format!("{base}/charges/{charge}/cancel")).bearer_auth(token).json(&json!({ "amount": { "value": cents(amount) } }))
        }
        "mercadopago" => {
            let token = i.secret("access_token")?;
            if refund {
                state.http.post(format!("https://api.mercadopago.com/v1/payments/{external_id}/refunds")).bearer_auth(token)
                    .header("X-Idempotency-Key", format!("refund-{external_id}"))
            } else {
                state.http.put(format!("https://api.mercadopago.com/v1/payments/{external_id}")).bearer_auth(token).json(&json!({ "status": "cancelled" }))
            }
        }
        other => return Err(AppError::BadRequest(format!("provedor de pagamento desconhecido: {other}"))),
    };
    integrations::call_json(&state.pool, Some(tenant_id), i, op, summary, request).await.map(|_| ())
}

/// Consulta o status real (webhook nunca é fonte de verdade para PagSeguro/MP).
pub async fn fetch_status(state: &AppState, tenant_id: &str, i: &Integration, external_id: &str) -> Result<Option<&'static str>, AppError> {
    let summary = json!({ "id": external_id });
    let request = match i.code.as_str() {
        "pagseguro" => state.http.get(format!("{}/orders/{external_id}", pagseguro_base(i))).bearer_auth(i.secret("token")?),
        "mercadopago" => state.http.get(format!("https://api.mercadopago.com/v1/payments/{external_id}")).bearer_auth(i.secret("access_token")?),
        "stripe" => state.http.get(format!("https://api.stripe.com/v1/checkout/sessions/{external_id}")).bearer_auth(i.secret("secret_key")?),
        _ => return Ok(None),
    };
    let out = integrations::call_json(&state.pool, Some(tenant_id), i, "consultar", summary, request).await?;
    Ok(match i.code.as_str() {
        "pagseguro" => match str_at(&out, "/charges/0/status").as_deref() {
            Some("PAID") => Some("aprovado"),
            Some("DECLINED") => Some("recusado"),
            Some("CANCELED") => Some("cancelado"),
            _ => None,
        },
        "mercadopago" => match str_at(&out, "/status").as_deref() {
            Some("approved") => Some("aprovado"),
            Some("rejected") => Some("recusado"),
            Some("cancelled") => Some("cancelado"),
            Some("refunded") => Some("estornado"),
            _ => None,
        },
        _ => match (str_at(&out, "/payment_status").as_deref(), str_at(&out, "/status").as_deref()) {
            (Some("paid"), _) => Some("aprovado"),
            (_, Some("expired")) => Some("cancelado"),
            _ => None,
        },
    })
}

/// `Stripe-Signature: t=...,v1=...` — HMAC-SHA256("{t}.{corpo}"), tolerância 5 min.
pub fn verify_stripe_signature(secret: &str, header: &str, body: &[u8], now: i64) -> bool {
    let mut t = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => t = v.parse::<i64>().ok(),
            Some(("v1", v)) => signatures.push(v.to_string()),
            _ => {}
        }
    }
    let Some(t) = t else { return false };
    if (now - t).abs() > 300 {
        return false;
    }
    signatures.iter().any(|sig| {
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
        mac.update(format!("{t}.").as_bytes());
        mac.update(body);
        hex::decode(sig).map(|s| mac.verify_slice(&s).is_ok()).unwrap_or(false)
    })
}

pub fn transition_allowed(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("pendente", "aprovado") | ("pendente", "recusado") | ("pendente", "cancelado") | ("pendente", "falhou") | ("aprovado", "estornado")
    )
}

/// Muda o status da transação e reflete no pedido, tudo na mesma transação.
/// Repetir o mesmo status é no-op (webhook reenviado não baixa estoque 2x).
pub async fn apply_status(pool: &PgPool, tenant_id: &str, tx_id: &str, new_status: &str, origin: &str) -> Result<bool, AppError> {
    let mut tx = tenant::tenant_tx(pool, tenant_id).await?;
    let row: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT status, order_id FROM payment_transactions WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(tx_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (current, order_id) = row.ok_or_else(|| AppError::NotFound("transação não encontrada".to_string()))?;
    if current == new_status {
        return Ok(false);
    }
    if !transition_allowed(&current, new_status) {
        return Err(AppError::Conflict(format!("pagamento \"{current}\" não pode virar \"{new_status}\"")));
    }
    sqlx::query(
        "UPDATE payment_transactions SET status = $1, updated_at = now(), \
         history = history || jsonb_build_array(jsonb_build_object('status', $1::text, 'origem', $3::text, 'em', now())) \
         WHERE id = $2",
    )
    .bind(new_status)
    .bind(tx_id)
    .bind(origin)
    .execute(&mut *tx)
    .await?;
    if let Some(order_id) = order_id {
        if new_status == "aprovado" {
            let changed = sqlx::query(
                "UPDATE orders SET payment_status = 'pago', updated_at = now()::text \
                 WHERE tenant_id = $1 AND id = $2 AND payment_status = 'pendente' AND status <> 'cancelado'",
            )
            .bind(tenant_id)
            .bind(&order_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if changed > 0 {
                orders_common::decrement_stock_for_order(&mut tx, tenant_id, &order_id).await?;
            }
        } else if new_status == "estornado" {
            let changed = sqlx::query(
                "UPDATE orders SET payment_status = 'reembolsado', updated_at = now()::text \
                 WHERE tenant_id = $1 AND id = $2 AND payment_status = 'pago'",
            )
            .bind(tenant_id)
            .bind(&order_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if changed > 0 {
                orders_common::restock_order_items(&mut tx, tenant_id, &order_id).await?;
            }
        }
    }
    tx.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripe_signature_roundtrip_and_tampering() {
        let mut mac = Hmac::<Sha256>::new_from_slice(b"whsec").unwrap();
        mac.update(b"1000.{\"a\":1}");
        let sig = hex::encode(mac.finalize().into_bytes());
        let header = format!("t=1000,v1={sig}");
        assert!(verify_stripe_signature("whsec", &header, b"{\"a\":1}", 1010));
        assert!(!verify_stripe_signature("whsec", &header, b"{\"a\":2}", 1010));
        assert!(!verify_stripe_signature("whsec", &header, b"{\"a\":1}", 5000));
    }

    #[test]
    fn only_valid_transitions() {
        assert!(transition_allowed("pendente", "aprovado"));
        assert!(transition_allowed("aprovado", "estornado"));
        assert!(!transition_allowed("recusado", "aprovado"));
        assert!(!transition_allowed("estornado", "aprovado"));
    }

    #[test]
    fn cents_rounds() {
        assert_eq!(cents(19.99), 1999);
        assert_eq!(cents(0.1 + 0.2), 30);
    }
}

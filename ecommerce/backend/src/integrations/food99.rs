//! 99Food Open Platform (protocolo próprio da 99Food).
//!
//! Contrato seguido (developer-food.99app.com/pt-BR/openapi):
//! - Host `https://openapi.didi-food.com`
//! - `GET /v1/auth/authtoken/get|refresh?app_id&app_secret&app_shop_id`
//! - `POST /v1/order/order/confirm|cancel`, `GET /v1/order/order/ready|delivered`
//! - Webhook `orderNew` etc.; assinatura no header `didi-header-sign` =
//!   MD5(corpo bruto + app_secret); resposta esperada `{"errno":0,"errmsg":"ok"}`
//! - Valores monetários em centavos; ids são inteiros de 64 bits.
//!
//! Modo real NÃO foi validado contra a 99Food (exige app aprovado).

use md5::{Digest, Md5};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};
use crate::orders_common;
use crate::state::AppState;
use crate::tenant;

const DEFAULT_BASE: &str = "https://openapi.didi-food.com";

pub fn sign(raw_body: &[u8], app_secret: &str) -> String {
    let mut h = Md5::new();
    h.update(raw_body);
    h.update(app_secret.as_bytes());
    hex::encode(h.finalize())
}

pub fn verify_signature(raw_body: &[u8], app_secret: &str, header: Option<&str>) -> bool {
    header.map(|h| h.trim().eq_ignore_ascii_case(&sign(raw_body, app_secret))).unwrap_or(false)
}

/// Loja dona do `app_shop_id` (configurado por loja; sem configuração, o slug).
pub async fn tenant_for_shop(pool: &PgPool, app_shop_id: &str) -> Result<Option<String>, AppError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT tenant_id FROM tenant_integrations WHERE code = '99food' AND config->>'app_shop_id' = $1",
    )
    .bind(app_shop_id)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = row {
        return Ok(Some(id));
    }
    let by_slug: Option<(String,)> = sqlx::query_as("SELECT id FROM tenants WHERE slug = $1")
        .bind(app_shop_id)
        .fetch_optional(pool)
        .await?;
    Ok(by_slug.map(|(id,)| id))
}

#[derive(Debug, Serialize)]
pub struct ImportOutcome {
    pub food99_id: String,
    pub order_id: String,
    pub duplicated: bool,
}

#[derive(Debug, PartialEq)]
pub struct ParsedItem {
    pub app_item_id: String,
    pub name: String,
    pub quantity: i64,
    pub unit_price: f64,
}

#[derive(Debug)]
pub struct ParsedOrder {
    pub external_id: String,
    pub customer_name: String,
    pub phone: String,
    pub address: String,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub total: f64,
    pub delivery_price: f64,
    pub items: Vec<ParsedItem>,
}

fn cents(v: Option<&Value>) -> f64 {
    v.and_then(|v| v.as_i64()).unwrap_or(0) as f64 / 100.0
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

fn id_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

pub fn parse_order(payload: &Value) -> Result<ParsedOrder, AppError> {
    let bad = |what: &str| AppError::BadRequest(format!("pedido 99Food inválido: {what}"));
    let data = payload.get("data").ok_or_else(|| bad("sem data"))?;
    let info = data.get("order_info").unwrap_or(data);
    let external_id = id_string(data.get("order_id").or_else(|| info.get("order_id"))).ok_or_else(|| bad("sem order_id"))?;
    let addr = info.get("receive_address").cloned().unwrap_or(Value::Null);
    let name = [text(&addr, "name"), format!("{} {}", text(&addr, "first_name"), text(&addr, "last_name")).trim().to_string()]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "Cliente 99Food".to_string());
    let calling = text(&addr, "calling_code");
    let phone: String = format!("{calling}{}", text(&addr, "phone")).chars().filter(char::is_ascii_digit).collect();
    let items: Vec<ParsedItem> = info
        .get("order_items")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .map(|it| {
                    let quantity = it.get("amount").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
                    let sku = cents(it.get("sku_price"));
                    let total = cents(it.get("total_price"));
                    ParsedItem {
                        app_item_id: text(it, "app_item_id"),
                        name: text(it, "name"),
                        quantity,
                        unit_price: if total > 0.0 { total / quantity as f64 } else { sku },
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    if items.is_empty() {
        return Err(bad("sem itens"));
    }
    let price = info.get("price").cloned().unwrap_or(Value::Null);
    let delivery_price = cents(price.get("delivery_price"));
    let mut total = cents(price.get("real_pay_price"));
    if total <= 0.0 {
        total = items.iter().map(|i| i.unit_price * i.quantity as f64).sum::<f64>() + delivery_price;
    }
    Ok(ParsedOrder {
        external_id,
        customer_name: name,
        phone: if phone.is_empty() { "0000000000".to_string() } else { phone },
        address: text(&addr, "poi_address"),
        lat: addr.get("poi_lat").and_then(|v| v.as_f64()),
        lng: addr.get("poi_lng").and_then(|v| v.as_f64()),
        total,
        delivery_price,
        items,
    })
}

/// Cria o pedido da 99Food dentro da loja (aparece no Kanban/cozinha como
/// qualquer outro), já pago pela plataforma, com baixa de estoque.
pub async fn import_order(
    state: &AppState,
    tenant_id: &str,
    payload: &Value,
    mode: Mode,
) -> Result<ImportOutcome, AppError> {
    let parsed = parse_order(payload)?;
    let mut tx = tenant::tenant_tx(&state.pool, tenant_id).await?;
    let inserted: Option<(String,)> = sqlx::query_as(
        "INSERT INTO food99_orders (tenant_id, external_order_id, mode, payload) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (tenant_id, external_order_id) DO NOTHING RETURNING id",
    )
    .bind(tenant_id)
    .bind(&parsed.external_id)
    .bind(mode.as_str())
    .bind(payload)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((food99_id,)) = inserted else {
        let (food99_id, order_id): (String, Option<String>) = sqlx::query_as(
            "SELECT id, order_id FROM food99_orders WHERE tenant_id = $1 AND external_order_id = $2",
        )
        .bind(tenant_id)
        .bind(&parsed.external_id)
        .fetch_one(&mut *tx)
        .await?;
        return Ok(ImportOutcome { food99_id, order_id: order_id.unwrap_or_default(), duplicated: true });
    };

    let existing: Option<(String,)> =
        sqlx::query_as("SELECT id FROM customers WHERE tenant_id = $1 AND whatsapp = $2 LIMIT 1")
            .bind(tenant_id)
            .bind(&parsed.phone)
            .fetch_optional(&mut *tx)
            .await?;
    let customer_id = match existing {
        Some((id,)) => id,
        None => {
            let id = Uuid::new_v4().to_string();
            sqlx::query("INSERT INTO customers (id, tenant_id, name, whatsapp) VALUES ($1, $2, $3, $4)")
                .bind(&id)
                .bind(tenant_id)
                .bind(&parsed.customer_name)
                .bind(&parsed.phone)
                .execute(&mut *tx)
                .await?;
            id
        }
    };

    let order_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO orders (id, tenant_id, customer_id, customer_name, customer_whatsapp, delivery_type, address, \
         customer_lat, customer_lng, payment_method, payment_status, status, shipping_price, total, canal) \
         VALUES ($1, $2, $3, $4, $5, 'entrega', $6, $7, $8, 'cartao', 'pago', 'pendente', $9, $10, '99food')",
    )
    .bind(&order_id)
    .bind(tenant_id)
    .bind(&customer_id)
    .bind(&parsed.customer_name)
    .bind(&parsed.phone)
    .bind(&parsed.address)
    .bind(parsed.lat)
    .bind(parsed.lng)
    .bind(parsed.delivery_price)
    .bind(parsed.total)
    .execute(&mut *tx)
    .await?;

    for item in &parsed.items {
        // Cardápio publicado usa o id do produto como app_item_id; senão casa por nome.
        let product: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM products WHERE tenant_id = $1 AND (id = $2 OR lower(name) = lower($3)) \
             ORDER BY (id = $2) DESC LIMIT 1",
        )
        .bind(tenant_id)
        .bind(&item.app_item_id)
        .bind(&item.name)
        .fetch_optional(&mut *tx)
        .await?;
        let product_id = product.map(|p| p.0).unwrap_or_else(|| format!("99food:{}", item.app_item_id));
        sqlx::query(
            "INSERT INTO order_items (id, tenant_id, order_id, product_id, product_name, unit_price, quantity) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(tenant_id)
        .bind(&order_id)
        .bind(&product_id)
        .bind(&item.name)
        .bind(item.unit_price)
        .bind(item.quantity)
        .execute(&mut *tx)
        .await?;
    }
    orders_common::decrement_stock_for_order(&mut tx, tenant_id, &order_id).await?;
    sqlx::query("UPDATE food99_orders SET order_id = $1 WHERE id = $2")
        .bind(&order_id)
        .bind(&food99_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(ImportOutcome { food99_id, order_id, duplicated: false })
}

/// Pedido fictício no MESMO formato do webhook oficial, com produtos da loja.
pub async fn sample_order(pool: &PgPool, tenant_id: &str, app_shop_id: &str) -> Result<Value, AppError> {
    let products: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT id, name, price FROM products WHERE tenant_id = $1 AND active = 1 AND quantity > 0 ORDER BY random() LIMIT 2",
    )
    .bind(tenant_id)
    .fetch_all(pool)
    .await?;
    if products.is_empty() {
        return Err(AppError::BadRequest("cadastre ao menos um produto ativo com estoque antes de simular".to_string()));
    }
    let items: Vec<Value> = products
        .iter()
        .map(|(id, name, price)| {
            let c = (price * 100.0).round() as i64;
            json!({ "app_item_id": id, "name": name, "amount": 1, "sku_price": c, "total_price": c })
        })
        .collect();
    let subtotal: i64 = items.iter().map(|i| i["total_price"].as_i64().unwrap_or(0)).sum();
    let order_id = (Uuid::new_v4().as_u128() % 9_000_000_000_000_000_000u128) as i64;
    let now = chrono::Utc::now().timestamp();
    Ok(json!({
        "app_id": 0, "app_shop_id": app_shop_id, "timestamp": now, "type": "orderNew",
        "data": { "order_id": order_id, "order_info": {
            "order_id": order_id, "status": 100, "remark": "Pedido SIMULADO", "country": "BR", "create_time": now,
            "price": { "order_price": subtotal, "delivery_price": 700, "real_pay_price": subtotal + 700 },
            "receive_address": { "name": "Cliente 99Food (simulado)", "calling_code": "+55", "phone": "83900000099",
                "poi_address": "Av. Epitácio Pessoa, 1000 - João Pessoa - PB", "poi_lat": -7.1195, "poi_lng": -34.8450 },
            "order_items": items
        }}
    }))
}

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Confirm,
    Ready,
    Delivered,
    Cancel,
}

impl Action {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "confirmar" => Self::Confirm,
            "pronto" => Self::Ready,
            "entregue" => Self::Delivered,
            "cancelar" => Self::Cancel,
            _ => return None,
        })
    }
    fn operation(self) -> &'static str {
        match self {
            Self::Confirm => "order/confirm",
            Self::Ready => "order/ready",
            Self::Delivered => "order/delivered",
            Self::Cancel => "order/cancel",
        }
    }
    fn resulting_status(self) -> &'static str {
        match self {
            Self::Confirm => "confirmado",
            Self::Ready => "pronto",
            Self::Delivered => "entregue",
            Self::Cancel => "cancelado",
        }
    }
}

async fn check_errno(body: Value) -> Result<Value, AppError> {
    match body.get("errno").and_then(|v| v.as_i64()) {
        Some(0) => Ok(body),
        _ => Err(AppError::BadRequest(format!(
            "99Food recusou: {}",
            body.get("errmsg").and_then(|v| v.as_str()).unwrap_or("resposta inesperada")
        ))),
    }
}

async fn auth_token(state: &AppState, tenant_id: &str, i: &Integration) -> Result<String, AppError> {
    let base = i.setting("base_url").unwrap_or_else(|| DEFAULT_BASE.to_string());
    let query = [
        ("app_id", i.required_setting("app_id")?),
        ("app_secret", i.secret("app_secret")?),
        ("app_shop_id", i.required_setting("app_shop_id")?),
    ];
    let fetch = |path: &str| state.http.get(format!("{base}/v1/auth/authtoken/{path}")).query(&query);
    let summary = json!({ "app_shop_id": query[2].1 });
    let first = integrations::call_json(&state.pool, Some(tenant_id), i, "auth/get", summary.clone(), fetch("get")).await?;
    if let Some(t) = first.pointer("/data/auth_token").and_then(|v| v.as_str()) {
        return Ok(t.to_string());
    }
    integrations::call_json(&state.pool, Some(tenant_id), i, "auth/refresh", summary.clone(), fetch("refresh")).await?;
    let again = integrations::call_json(&state.pool, Some(tenant_id), i, "auth/get", summary, fetch("get")).await?;
    check_errno(again)
        .await?
        .pointer("/data/auth_token")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("99Food não devolveu auth_token".to_string()))
}

async fn call_action(state: &AppState, tenant_id: &str, i: &Integration, action: Action, external_id: &str) -> Result<(), AppError> {
    let order_id: i64 = external_id.parse().map_err(|_| AppError::BadRequest("order_id 99Food inválido".to_string()))?;
    let summary = json!({ "order_id": external_id });
    if i.mode == Mode::Simulado {
        integrations::log(&state.pool, Some(tenant_id), i, "out", action.operation(), summary, Ok(&json!({ "errno": 0, "errmsg": "ok", "simulado": true }))).await;
        return Ok(());
    }
    let token = auth_token(state, tenant_id, i).await?;
    let base = i.setting("base_url").unwrap_or_else(|| DEFAULT_BASE.to_string());
    let url = format!("{base}/v1/order/{}", action.operation());
    let request = match action {
        Action::Confirm => state.http.post(url).json(&json!({ "auth_token": token, "order_id": order_id })),
        Action::Cancel => state.http.post(url).json(&json!({ "auth_token": token, "order_id": order_id, "reason_id": 1080, "reason": "Cancelado pela loja" })),
        Action::Ready | Action::Delivered => state.http.get(url).query(&[("auth_token", token), ("order_id", external_id.to_string())]),
    };
    let body = integrations::call_json(&state.pool, Some(tenant_id), i, action.operation(), summary, request).await?;
    check_errno(body).await?;
    Ok(())
}

pub async fn apply_action(state: &AppState, tenant_id: &str, food99_id: &str, action: Action) -> Result<(), AppError> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT external_order_id, status FROM food99_orders WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(food99_id)
            .fetch_optional(&state.pool)
            .await?;
    let (external_id, status) = row.ok_or_else(|| AppError::NotFound("pedido 99Food não encontrado".to_string()))?;
    if status == "cancelado" || status == "entregue" || status == action.resulting_status() {
        return Err(AppError::Conflict(format!("pedido 99Food já está \"{status}\"")));
    }
    let integration = integrations::require(&state.pool, Some(tenant_id), "99food").await?;
    call_action(state, tenant_id, &integration, action, &external_id).await?;
    sqlx::query("UPDATE food99_orders SET status = $1, updated_at = now() WHERE id = $2")
        .bind(action.resulting_status())
        .bind(food99_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

/// Espelha o Kanban da loja na 99Food (best-effort, falha fica no log).
pub fn on_order_status(state: &AppState, tenant_id: &str, order_id: &str, status: &str) {
    let action = match status {
        "montando_pedido" => Action::Confirm,
        "pedido_pronto" => Action::Ready,
        "concluido" => Action::Delivered,
        "cancelado" => Action::Cancel,
        _ => return,
    };
    let (state, tenant_id, order_id) = (state.clone(), tenant_id.to_string(), order_id.to_string());
    tokio::spawn(async move {
        let row: Result<Option<(String,)>, _> =
            sqlx::query_as("SELECT id FROM food99_orders WHERE tenant_id = $1 AND order_id = $2")
                .bind(&tenant_id)
                .bind(&order_id)
                .fetch_optional(&state.pool)
                .await;
        if let Ok(Some((id,))) = row {
            if let Err(e) = apply_action(&state, &tenant_id, &id, action).await {
                tracing::warn!("99food sync do pedido {order_id} falhou: {}", e.message());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_documented_scheme() {
        // MD5("{}" + "s") calculado como a doc descreve.
        let s = sign(b"{}", "s");
        assert!(verify_signature(b"{}", "s", Some(&s.to_uppercase())));
        assert!(!verify_signature(b"{}", "outro", Some(&s)));
        assert!(!verify_signature(b"{}", "s", None));
    }

    #[test]
    fn parses_official_shape_with_cents_and_big_ids() {
        let p = json!({"type":"orderNew","app_shop_id":"7093","data":{"order_id":1152921547153933576i64,"order_info":{
            "price":{"delivery_price":500,"real_pay_price":8000},
            "receive_address":{"first_name":"Ana","last_name":"Lima","calling_code":"+55","phone":"83999990000","poi_address":"Rua A"},
            "order_items":[{"app_item_id":"p1","name":"X","amount":2,"sku_price":3750,"total_price":7500}]}}});
        let o = parse_order(&p).unwrap();
        assert_eq!(o.external_id, "1152921547153933576");
        assert_eq!(o.customer_name, "Ana Lima");
        assert_eq!(o.phone, "5583999990000");
        assert_eq!(o.total, 80.0);
        assert_eq!(o.items[0].unit_price, 37.5);
    }
}

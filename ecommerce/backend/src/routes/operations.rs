//! Operação da loja: estoque (ledger, ajustes, alertas), CRM com campanhas e
//! consentimento (LGPD) e impressão térmica.

use std::net::IpAddr;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::auth::AdminUser;
use crate::error::AppError;
use crate::features::{self, Feature};
use crate::state::AppState;
use crate::tenant;

async fn json_rows<'q>(state: &AppState, sql: &str, tenant_id: &str) -> Result<Value, AppError> {
    let wrapped = format!("SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM ({sql}) q");
    Ok(sqlx::query_scalar(&wrapped).bind(tenant_id).fetch_one(&state.pool).await?)
}

// ───────────────────────── Estoque ─────────────────────────

#[derive(Debug, Deserialize)]
pub struct MovementQuery {
    pub product_id: Option<String>,
}

pub async fn stock_movements(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Query(q): Query<MovementQuery>,
) -> Result<Json<Value>, AppError> {
    let out: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM ( \
           SELECT m.id, m.entity_type, m.entity_id, COALESCE(p.name, i.name) AS name, m.delta, m.quantity_after, m.reason, m.order_id, m.created_at \
           FROM stock_movements m \
           LEFT JOIN products p ON m.entity_type = 'product' AND p.id = m.entity_id AND p.tenant_id = m.tenant_id \
           LEFT JOIN ingredients i ON m.entity_type = 'ingredient' AND i.id = m.entity_id AND i.tenant_id = m.tenant_id \
           WHERE m.tenant_id = $1 AND ($2::text IS NULL OR m.entity_id = $2) ORDER BY m.created_at DESC LIMIT 200) q",
    )
    .bind(&claims.tenant_id)
    .bind(q.product_id.filter(|s| !s.is_empty()))
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(out))
}

/// Posição atual + alertas (estoque <= mínimo; sem mínimo, alerta só zerado).
pub async fn stock_report(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    let products = json_rows(
        &state,
        "SELECT p.id, p.name, c.name AS category, p.quantity, p.low_stock_threshold, p.price, p.cost_price, p.origin_type, \
           (p.quantity <= COALESCE(p.low_stock_threshold, 0)) AS low, \
           COALESCE((SELECT -SUM(m.delta) FROM stock_movements m WHERE m.tenant_id = p.tenant_id AND m.entity_id = p.id AND m.delta < 0), 0) AS total_out \
         FROM products p LEFT JOIN categories c ON c.id = p.category_id WHERE p.tenant_id = $1 ORDER BY low DESC, p.name",
        &claims.tenant_id,
    )
    .await?;
    let empty = Vec::new();
    let list = products.as_array().unwrap_or(&empty);
    let low = list.iter().filter(|p| p["low"] == true).count();
    let value: f64 = list
        .iter()
        .map(|p| p["quantity"].as_f64().unwrap_or(0.0).max(0.0) * p["cost_price"].as_f64().or(p["price"].as_f64()).unwrap_or(0.0))
        .sum();
    Ok(Json(json!({ "products": products, "low_count": low, "stock_value": (value * 100.0).round() / 100.0 })))
}

#[derive(Debug, Deserialize)]
pub struct AdjustInput {
    pub product_id: String,
    pub new_quantity: i64,
    pub reason: String,
}

pub async fn adjust_stock(state: &AppState, tenant_id: &str, input: &AdjustInput) -> Result<Value, AppError> {
    let reason = input.reason.trim();
    if input.new_quantity < 0 {
        return Err(AppError::BadRequest("quantidade não pode ser negativa".to_string()));
    }
    if reason.is_empty() || reason.len() > 120 {
        return Err(AppError::BadRequest("informe o motivo do ajuste (até 120 caracteres)".to_string()));
    }
    let mut tx = tenant::tenant_tx(&state.pool, tenant_id).await?;
    sqlx::query("SELECT set_config('app.stock_reason', $1, true)")
        .bind(format!("ajuste: {reason}"))
        .execute(&mut *tx)
        .await?;
    let row: Option<(String, i64)> = sqlx::query_as(
        "UPDATE products SET quantity = $1 WHERE tenant_id = $2 AND id = $3 AND origin_type = 'manual' RETURNING name, quantity",
    )
    .bind(input.new_quantity)
    .bind(tenant_id)
    .bind(&input.product_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (name, quantity) = row.ok_or_else(|| {
        AppError::NotFound("produto não encontrado (produtos de ficha técnica são calculados pelos insumos)".to_string())
    })?;
    tx.commit().await?;
    Ok(json!({ "product_id": input.product_id, "name": name, "quantity": quantity }))
}

pub async fn stock_adjust(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<AdjustInput>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(adjust_stock(&state, &claims.tenant_id, &input).await?))
}

// ───────────────────────── CRM ─────────────────────────

/// Base única de CRM a partir dos pedidos reais da loja.
pub const CRM_SQL: &str = "\
WITH base AS ( \
  SELECT o.customer_whatsapp AS whatsapp, \
    (array_agg(o.customer_name ORDER BY o.created_at DESC))[1] AS name, \
    COUNT(*) AS orders, \
    COUNT(*) FILTER (WHERE o.payment_status = 'pago') AS paid_orders, \
    COALESCE(SUM(o.total) FILTER (WHERE o.payment_status = 'pago'), 0)::float8 AS total_spent, \
    MIN(o.created_at::timestamptz) AS first_order, MAX(o.created_at::timestamptz) AS last_order \
  FROM orders o WHERE o.tenant_id = $1 AND o.status <> 'cancelado' AND length(o.customer_whatsapp) >= 8 \
  GROUP BY o.customer_whatsapp) \
SELECT b.whatsapp, b.name, b.orders, b.paid_orders, round(b.total_spent::numeric, 2)::float8 AS total_spent, \
  round((b.total_spent / GREATEST(b.paid_orders, 1))::numeric, 2)::float8 AS average_ticket, \
  b.first_order, b.last_order, EXTRACT(day FROM now() - b.last_order)::int AS days_since_last, \
  round((b.orders / GREATEST(EXTRACT(epoch FROM now() - b.first_order) / 2592000.0, 1))::numeric, 2)::float8 AS orders_per_month, \
  CASE WHEN now() - b.last_order > interval '30 days' THEN 'inativo' \
       WHEN b.orders >= 3 THEN 'recorrente' ELSE 'novo' END AS segment, \
  (b.total_spent / GREATEST(b.paid_orders, 1) >= 100) AS high_ticket, \
  c.marketing_opt_in \
FROM base b LEFT JOIN customer_consents c ON c.tenant_id = $1 AND c.whatsapp = b.whatsapp \
ORDER BY b.total_spent DESC LIMIT 1000";

pub async fn crm_customers(state: &AppState, tenant_id: &str) -> Result<Value, AppError> {
    json_rows(state, CRM_SQL, tenant_id).await
}

pub fn in_audience(customer: &Value, audience: &str) -> bool {
    match audience {
        "todos" => true,
        "recorrentes" => customer["segment"] == "recorrente",
        "inativos" => customer["segment"] == "inativo",
        "novos" => customer["segment"] == "novo",
        "alto_ticket" => customer["high_ticket"] == true,
        _ => false,
    }
}

pub async fn crm_insights(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Crm).await?;
    let customers = crm_customers(&state, &claims.tenant_id).await?;
    let list = customers.as_array().cloned().unwrap_or_default();
    let count = |a: &str| list.iter().filter(|c| in_audience(c, a)).count();
    let revenue: f64 = list.iter().map(|c| c["total_spent"].as_f64().unwrap_or(0.0)).sum();
    let paid: f64 = list.iter().map(|c| c["paid_orders"].as_f64().unwrap_or(0.0)).sum();
    Ok(Json(json!({
        "summary": { "customers": list.len(), "recurring": count("recorrentes"), "inactive": count("inativos"),
                     "new": count("novos"), "high_ticket": count("alto_ticket"),
                     "opted_in": list.iter().filter(|c| c["marketing_opt_in"] == true).count(),
                     "revenue": (revenue * 100.0).round() / 100.0,
                     "average_ticket": if paid > 0.0 { (revenue / paid * 100.0).round() / 100.0 } else { 0.0 } },
        "customers": customers
    })))
}

#[derive(Debug, Deserialize)]
pub struct ConsentInput {
    pub whatsapp: String,
    pub opt_in: bool,
}

pub async fn crm_consent(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<ConsentInput>,
) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Crm).await?;
    if input.whatsapp.trim().len() < 8 {
        return Err(AppError::BadRequest("whatsapp inválido".to_string()));
    }
    sqlx::query(
        "INSERT INTO customer_consents (tenant_id, whatsapp, marketing_opt_in) VALUES ($1, $2, $3) \
         ON CONFLICT (tenant_id, whatsapp) DO UPDATE SET marketing_opt_in = $3, source = 'painel', updated_at = now()",
    )
    .bind(&claims.tenant_id)
    .bind(input.whatsapp.trim())
    .bind(input.opt_in)
    .execute(&state.pool)
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn campaigns(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Crm).await?;
    Ok(Json(json_rows(&state, "SELECT * FROM campaigns WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100", &claims.tenant_id).await?))
}

#[derive(Debug, Deserialize)]
pub struct CampaignInput {
    pub name: String,
    pub kind: String,
    pub audience: String,
    pub message: String,
    #[serde(default)]
    pub coupon_code: Option<String>,
}

pub async fn create_campaign(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<CampaignInput>,
) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Crm).await?;
    if input.name.trim().is_empty() || input.message.trim().is_empty() || input.message.len() > 1000 {
        return Err(AppError::BadRequest("informe nome e mensagem (até 1000 caracteres)".to_string()));
    }
    if !matches!(input.kind.as_str(), "fidelizacao" | "recuperacao" | "promocao")
        || !matches!(input.audience.as_str(), "todos" | "recorrentes" | "inativos" | "novos" | "alto_ticket")
    {
        return Err(AppError::BadRequest("tipo ou público inválido".to_string()));
    }
    let store = tenant::load_tenant(&state.pool, &claims.tenant_id).await?;
    let customers = crm_customers(&state, &claims.tenant_id).await?;
    let audience: Vec<Value> = customers.as_array().cloned().unwrap_or_default().into_iter().filter(|c| in_audience(c, &input.audience)).collect();
    let coupon = input.coupon_code.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_uppercase);
    let (mut sent, mut skipped, mut failed) = (0i32, 0i32, 0i32);
    for customer in &audience {
        // LGPD: sem consentimento explícito não envia marketing.
        if customer["marketing_opt_in"] != true {
            skipped += 1;
            continue;
        }
        let name = customer["name"].as_str().unwrap_or("").split_whitespace().next().unwrap_or("");
        let mut text = input.message.replace("{nome}", name).replace("{loja}", &store.name);
        if let Some(code) = &coupon {
            text = format!("{text}\n\nCupom: {code}");
        }
        text.push_str("\n\nPara não receber mais, responda SAIR.");
        if crate::whatsapp::notify_sequential(&state, &store.whatsapp_instance, customer["whatsapp"].as_str().unwrap_or(""), &text).await {
            sent += 1;
        } else {
            failed += 1;
        }
    }
    sqlx::query(
        "INSERT INTO campaigns (tenant_id, name, kind, audience, message, coupon_code, total_audience, sent, skipped_no_consent, failed) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(&claims.tenant_id)
    .bind(input.name.trim())
    .bind(&input.kind)
    .bind(&input.audience)
    .bind(&input.message)
    .bind(&coupon)
    .bind(audience.len() as i32)
    .bind(sent)
    .bind(skipped)
    .bind(failed)
    .execute(&state.pool)
    .await?;
    campaigns(State(state), AdminUser(claims)).await
}

// ───────────────────────── Impressão térmica ─────────────────────────

pub async fn printers(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Impressao).await?;
    Ok(Json(json_rows(&state, "SELECT * FROM printers WHERE tenant_id = $1 ORDER BY created_at", &claims.tenant_id).await?))
}

#[derive(Debug, Deserialize)]
pub struct PrinterInput {
    pub name: String,
    pub sector: String,
    pub kind: String,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default = "default_columns")]
    pub columns: i32,
}

fn default_columns() -> i32 {
    48
}

/// Impressora de rede: só IP de rede local, porta RAW 9100 (evita SSRF).
pub fn lan_ip(address: &str) -> Result<IpAddr, AppError> {
    let ip: IpAddr = address.trim().parse().map_err(|_| AppError::BadRequest("informe o IP da impressora (ex.: 192.168.0.50)".to_string()))?;
    match ip {
        IpAddr::V4(v4) if v4.is_private() => Ok(ip),
        _ => Err(AppError::BadRequest("só IPs de rede local (10.x, 172.16-31.x, 192.168.x)".to_string())),
    }
}

pub async fn create_printer(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<PrinterInput>,
) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Impressao).await?;
    if input.name.trim().is_empty() || !matches!(input.sector.as_str(), "geral" | "cozinha" | "balcao" | "caixa") {
        return Err(AppError::BadRequest("nome e setor são obrigatórios".to_string()));
    }
    let address = match input.kind.as_str() {
        "rede" => Some(lan_ip(input.address.as_deref().unwrap_or(""))?.to_string()),
        "local" => None,
        _ => return Err(AppError::BadRequest("tipo deve ser local ou rede".to_string())),
    };
    if !(24..=64).contains(&input.columns) {
        return Err(AppError::BadRequest("colunas entre 24 e 64".to_string()));
    }
    sqlx::query("INSERT INTO printers (tenant_id, name, sector, kind, address, columns) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(&claims.tenant_id)
        .bind(input.name.trim())
        .bind(&input.sector)
        .bind(&input.kind)
        .bind(address)
        .bind(input.columns)
        .execute(&state.pool)
        .await?;
    printers(State(state), AdminUser(claims)).await
}

pub async fn delete_printer(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    sqlx::query("DELETE FROM printers WHERE tenant_id = $1 AND id = $2")
        .bind(&claims.tenant_id)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    printers(State(state), AdminUser(claims)).await
}

pub struct Ticket {
    pub store: String,
    pub doc_type: String,
    pub order_ref: String,
    pub customer: String,
    pub delivery: String,
    pub items: Vec<(i64, String, f64)>,
    pub shipping: f64,
    pub total: f64,
    pub payment: String,
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.extend(word.chars().take(width));
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn pair(left: &str, right: &str, width: usize) -> String {
    let room = width.saturating_sub(right.chars().count() + 1);
    let left: String = left.chars().take(room).collect();
    let pad = width.saturating_sub(left.chars().count() + right.chars().count());
    format!("{left}{}{right}", " ".repeat(pad))
}

/// Texto monoespaçado do documento. Cozinha não leva preço.
pub fn render(t: &Ticket, width: usize) -> String {
    let center = |s: &str| format!("{}{s}", " ".repeat(width.saturating_sub(s.chars().count()) / 2));
    let rule = "-".repeat(width);
    let kitchen = t.doc_type == "cozinha";
    let title = match t.doc_type.as_str() {
        "cozinha" => "COZINHA",
        "comprovante" => "COMPROVANTE (NAO FISCAL)",
        "comanda" => "COMANDA",
        _ => "PEDIDO",
    };
    let mut out = vec![center(&t.store), center(title), center(&t.order_ref), rule.clone()];
    out.extend(wrap(&format!("Cliente: {}", t.customer), width));
    out.extend(wrap(&t.delivery, width));
    out.push(rule.clone());
    for (qty, name, unit) in &t.items {
        let label = format!("{qty}x {name}");
        if kitchen {
            out.extend(wrap(&label, width));
        } else {
            out.push(pair(&label, &format!("{:.2}", *qty as f64 * unit), width));
        }
    }
    if !kitchen {
        out.push(rule);
        if t.shipping > 0.0 {
            out.push(pair("Entrega", &format!("{:.2}", t.shipping), width));
        }
        out.push(pair("TOTAL", &format!("R$ {:.2}", t.total), width));
        out.push(format!("Pagamento: {}", t.payment));
    }
    out.join("\n") + "\n"
}

/// ESC/POS: init, code page CP860 (português), texto, avanço e corte parcial.
pub fn escpos(text: &str) -> Vec<u8> {
    let mut out = vec![0x1B, 0x40, 0x1B, 0x74, 3];
    for c in text.chars() {
        out.push(match c {
            'á' => 0xA0, 'é' => 0x82, 'í' => 0xA1, 'ó' => 0xA2, 'ú' => 0xA3, 'ã' => 0x84, 'õ' => 0x94, 'ç' => 0x87,
            'â' => 0x83, 'ê' => 0x88, 'ô' => 0x93, 'à' => 0x85, 'Á' => 0x86, 'É' => 0x90, 'Ç' => 0x80, 'Ã' => 0x8E,
            c if c.is_ascii() => c as u8,
            _ => b'?',
        });
    }
    out.extend_from_slice(&[b'\n', b'\n', b'\n', 0x1D, 0x56, 0x01]);
    out
}

#[derive(Debug, Deserialize)]
pub struct PrintInput {
    pub order_id: String,
    pub doc_type: String,
    #[serde(default)]
    pub printer_id: Option<String>,
}

pub async fn print(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<PrintInput>,
) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Impressao).await?;
    if !matches!(input.doc_type.as_str(), "pedido" | "cozinha" | "comprovante" | "comanda") {
        return Err(AppError::BadRequest("tipo de documento inválido".to_string()));
    }
    let order: Option<(String, String, Option<String>, f64, f64, String, String)> = sqlx::query_as(
        "SELECT customer_name, delivery_type, address, shipping_price, total, payment_method, payment_status \
         FROM orders WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&claims.tenant_id)
    .bind(&input.order_id)
    .fetch_optional(&state.pool)
    .await?;
    let (customer, delivery_type, address, shipping, total, method, paid) =
        order.ok_or_else(|| AppError::NotFound("pedido não encontrado".to_string()))?;
    let items: Vec<(i64, String, f64)> = sqlx::query_as(
        "SELECT quantity, product_name, unit_price FROM order_items WHERE tenant_id = $1 AND order_id = $2",
    )
    .bind(&claims.tenant_id)
    .bind(&input.order_id)
    .fetch_all(&state.pool)
    .await?;
    // Sem impressora escolhida: a do setor do documento, se houver.
    let sector = if input.doc_type == "cozinha" { "cozinha" } else { "caixa" };
    let printer: Option<(String, String, Option<String>, i32)> = sqlx::query_as(
        "SELECT id, kind, address, columns FROM printers WHERE tenant_id = $1 AND active \
         AND ($2::text IS NULL AND sector IN ($3, 'geral') OR id = $2) ORDER BY (sector = $3) DESC LIMIT 1",
    )
    .bind(&claims.tenant_id)
    .bind(&input.printer_id)
    .bind(sector)
    .fetch_optional(&state.pool)
    .await?;
    if input.printer_id.is_some() && printer.is_none() {
        return Err(AppError::NotFound("impressora não encontrada".to_string()));
    }
    let store = tenant::load_tenant(&state.pool, &claims.tenant_id).await?;
    let ticket = Ticket {
        store: store.name,
        doc_type: input.doc_type.clone(),
        order_ref: format!("#{}", crate::orders_common::short_id(&input.order_id)),
        customer,
        delivery: if delivery_type == "entrega" { format!("Entrega: {}", address.unwrap_or_default()) } else { "Retirada no local".to_string() },
        items,
        shipping,
        total,
        payment: format!("{method} ({paid})"),
    };
    let columns = printer.as_ref().map(|p| p.3).unwrap_or(48) as usize;
    let content = render(&ticket, columns);
    let bytes = escpos(&content);
    let mut status = "visualizacao";
    let mut error = None;
    if let Some((_, kind, Some(address), _)) = &printer {
        if kind == "rede" {
            let ip = lan_ip(address)?;
            let sent = tokio::time::timeout(Duration::from_secs(5), async {
                let mut stream = tokio::net::TcpStream::connect((ip, 9100)).await?;
                stream.write_all(&bytes).await?;
                stream.shutdown().await
            })
            .await;
            match sent {
                Ok(Ok(())) => status = "impresso",
                Ok(Err(e)) => (status, error) = ("falhou", Some(e.to_string())),
                Err(_) => (status, error) = ("falhou", Some("impressora não respondeu em 5s".to_string())),
            }
        }
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let id: String = sqlx::query_scalar(
        "INSERT INTO print_jobs (tenant_id, printer_id, order_id, doc_type, content, escpos_base64, status, error) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&claims.tenant_id)
    .bind(printer.map(|p| p.0))
    .bind(&input.order_id)
    .bind(&input.doc_type)
    .bind(&content)
    .bind(&encoded)
    .bind(status)
    .bind(&error)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(json!({ "id": id, "status": status, "error": error, "content": content, "escpos_base64": encoded })))
}

pub async fn print_jobs(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    Ok(Json(
        json_rows(&state, "SELECT id, order_id, doc_type, status, error, content, created_at FROM print_jobs WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50", &claims.tenant_id).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(kind: &str) -> Ticket {
        Ticket {
            store: "Loja".into(), doc_type: kind.into(), order_ref: "#abc".into(), customer: "Ana".into(),
            delivery: "Retirada no local".into(), items: vec![(2, "Hambúrguer".into(), 10.0)], shipping: 0.0, total: 20.0, payment: "pix".into(),
        }
    }

    #[test]
    fn kitchen_ticket_has_no_prices() {
        let k = render(&ticket("cozinha"), 32);
        assert!(k.contains("2x Hambúrguer") && !k.contains("20.00"));
        let c = render(&ticket("comprovante"), 32);
        assert!(c.contains("R$ 20.00"));
        assert!(c.lines().all(|l| l.chars().count() <= 32));
    }

    #[test]
    fn escpos_starts_with_init_and_ends_with_cut() {
        let b = escpos("ção");
        assert_eq!(&b[..2], &[0x1B, 0x40]);
        assert_eq!(&b[b.len() - 3..], &[0x1D, 0x56, 0x01]);
    }

    #[test]
    fn only_private_ips() {
        assert!(lan_ip("192.168.0.10").is_ok());
        assert!(lan_ip("127.0.0.1").is_err());
        assert!(lan_ip("8.8.8.8").is_err());
        assert!(lan_ip("169.254.169.254").is_err());
    }

    #[test]
    fn audience_filter() {
        let c = serde_json::json!({"segment": "inativo", "high_ticket": false});
        assert!(in_audience(&c, "inativos") && in_audience(&c, "todos") && !in_audience(&c, "recorrentes"));
    }
}

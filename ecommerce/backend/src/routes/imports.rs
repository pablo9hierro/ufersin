//! Cadastro inteligente: importação em massa (CSV, XLSX, TXT, XML de NF-e de
//! fornecedor) com pré-visualização, mapeamento, deduplicação e relatório de
//! erros; e sugestão de cadastro por IA a partir de foto.

use std::collections::HashMap;
use std::io::Cursor;

use axum::extract::{Multipart, State};
use axum::Json;
use base64::Engine;
use calamine::Reader;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::AdminUser;
use crate::error::AppError;
use crate::features::{self, Feature};
use crate::integrations::{self, Integration, Mode};
use crate::state::AppState;
use crate::tenant;

const MAX_ROWS: usize = 2000;
const FIELDS: [&str; 7] = ["name", "price", "quantity", "category", "barcode", "description", "cost_price"];

async fn read_upload(mut multipart: Multipart) -> Result<(String, String, Vec<u8>), AppError> {
    while let Some(field) = multipart.next_field().await.map_err(|e| AppError::BadRequest(format!("upload inválido: {e}")))? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("arquivo").to_string();
        let kind = field.content_type().unwrap_or("").to_string();
        let bytes = field.bytes().await.map_err(|e| AppError::BadRequest(format!("upload inválido: {e}")))?;
        return Ok((name, kind, bytes.to_vec()));
    }
    Err(AppError::BadRequest("envie o arquivo no campo \"file\"".to_string()))
}

/// UTF-8 (com ou sem BOM); planilhas antigas em Latin-1 também são aceitas.
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub fn parse_delimited(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let first = text.lines().next().unwrap_or("");
    let delimiter = [b';', b'\t', b'|', b',']
        .into_iter()
        .max_by_key(|d| (first.bytes().filter(|b| b == d).count(), *d == b';'))
        .unwrap_or(b';');
    let mut reader = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(false).flexible(true).from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| AppError::BadRequest(format!("arquivo inválido: {e}")))?;
        let row: Vec<String> = record.iter().map(|c| c.trim().to_string()).collect();
        if row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
        if rows.len() > MAX_ROWS + 1 {
            return Err(AppError::BadRequest(format!("limite de {MAX_ROWS} linhas por importação")));
        }
    }
    Ok(rows)
}

fn parse_xlsx(bytes: Vec<u8>) -> Result<Vec<Vec<String>>, AppError> {
    let bad = |e: String| AppError::BadRequest(format!("planilha inválida: {e}"));
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let sheet = book.sheet_names().first().cloned().ok_or_else(|| bad("sem abas".to_string()))?;
    let range = book.worksheet_range(&sheet).map_err(|e| bad(e.to_string()))?;
    if range.height() > MAX_ROWS + 1 {
        return Err(AppError::BadRequest(format!("limite de {MAX_ROWS} linhas por importação")));
    }
    Ok(range
        .rows()
        .map(|r| r.iter().map(|c| c.to_string().trim().to_string()).collect::<Vec<_>>())
        .filter(|r| r.iter().any(|c| !c.is_empty()))
        .collect())
}

/// Itens (`det/prod`) de uma NF-e de fornecedor. Só leitura de produtos —
/// nada fiscal é gravado.
pub fn parse_nfe(xml: &str) -> Result<Vec<Vec<String>>, AppError> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let header = vec!["nome", "preco", "quantidade", "categoria", "codigo_barras", "descricao", "custo"];
    let mut rows = vec![header.into_iter().map(str::to_string).collect::<Vec<_>>()];
    let mut inside = false;
    let mut tag = String::new();
    let mut item: HashMap<String, String> = HashMap::new();
    loop {
        match reader.read_event() {
            Err(e) => return Err(AppError::BadRequest(format!("XML inválido: {e}"))),
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                tag = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if tag == "prod" {
                    inside = true;
                    item.clear();
                }
            }
            Ok(Event::Text(t)) if inside => {
                let value = t.unescape().map_err(|e| AppError::BadRequest(format!("XML inválido: {e}")))?;
                item.entry(tag.clone()).or_default().push_str(value.trim());
            }
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == b"prod" && inside {
                    inside = false;
                    let get = |k: &str| item.get(k).cloned().unwrap_or_default();
                    let ean = get("cEAN");
                    let ean = if ean.chars().all(|c| c.is_ascii_digit()) { ean } else { String::new() };
                    let unit = get("vUnCom");
                    rows.push(vec![get("xProd"), unit.clone(), get("qCom"), String::new(), ean, format!("Cód. fornecedor {}", get("cProd")), unit]);
                    if rows.len() > MAX_ROWS + 1 {
                        return Err(AppError::BadRequest(format!("limite de {MAX_ROWS} itens por importação")));
                    }
                }
                tag.clear();
            }
            _ => {}
        }
    }
    if rows.len() == 1 {
        return Err(AppError::BadRequest("nenhum produto encontrado no XML".to_string()));
    }
    Ok(rows)
}

pub fn suggest_mapping(header: &[String]) -> HashMap<&'static str, usize> {
    let synonyms: [(&str, &[&str]); 7] = [
        ("name", &["nome", "produto", "name", "titulo", "item", "xprod"]),
        ("price", &["preco", "preco venda", "valor", "price", "venda"]),
        ("quantity", &["quantidade", "estoque", "qtd", "qtde", "quantity", "saldo"]),
        ("category", &["categoria", "grupo", "category", "departamento"]),
        ("barcode", &["codigo barras", "ean", "gtin", "barcode", "codigo de barras"]),
        ("description", &["descricao", "description", "detalhes"]),
        ("cost_price", &["custo", "preco custo", "preco de custo", "cost"]),
    ];
    let normalize = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| match c {
                'á' | 'ã' | 'â' | 'à' => 'a', 'é' | 'ê' => 'e', 'í' => 'i', 'ó' | 'ô' | 'õ' => 'o', 'ú' => 'u', 'ç' => 'c', '_' | '-' | '.' => ' ',
                other => other,
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    let headers: Vec<String> = header.iter().map(|h| normalize(h)).collect();
    let mut out = HashMap::new();
    for (field, names) in synonyms {
        if let Some(i) = headers.iter().position(|h| names.contains(&h.as_str())) {
            out.insert(field, i);
        }
    }
    out
}

pub async fn preview(State(state): State<AppState>, AdminUser(claims): AdminUser, multipart: Multipart) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Importacao).await?;
    let (filename, _, bytes) = read_upload(multipart).await?;
    let lower = filename.to_lowercase();
    let (source, rows) = if lower.ends_with(".xlsx") || lower.ends_with(".xls") || lower.ends_with(".ods") {
        ("xlsx", parse_xlsx(bytes)?)
    } else if lower.ends_with(".xml") {
        ("xml", parse_nfe(&decode_text(&bytes))?)
    } else if lower.ends_with(".csv") || lower.ends_with(".txt") || lower.ends_with(".tsv") {
        (if lower.ends_with(".txt") { "txt" } else { "csv" }, parse_delimited(&decode_text(&bytes))?)
    } else {
        return Err(AppError::BadRequest("formatos aceitos: CSV, TXT, XLSX/XLS/ODS e XML de NF-e".to_string()));
    };
    let mut rows = rows.into_iter();
    let header = rows.next().ok_or_else(|| AppError::BadRequest("arquivo vazio".to_string()))?;
    let rows: Vec<Vec<String>> = rows.collect();
    Ok(Json(json!({ "filename": filename, "source": source, "columns": header, "mapping": suggest_mapping(&header), "rows": rows, "fields": FIELDS })))
}

/// "1.234,56", "1234.56", "R$ 12,00" → número.
pub fn number(raw: &str) -> Option<f64> {
    let s: String = raw.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-')).collect();
    if s.is_empty() {
        return None;
    }
    let s = match (s.rfind(','), s.rfind('.')) {
        (Some(c), Some(d)) if c > d => s.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => s.replace(',', ""),
        (Some(_), None) => s.replace(',', "."),
        _ => s,
    };
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

#[derive(Debug, Deserialize)]
pub struct CommitInput {
    pub rows: Vec<HashMap<String, String>>,
    /// "ignorar" | "atualizar" | "somar_estoque"
    pub on_duplicate: String,
    pub filename: String,
    pub source: String,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
pub struct RowResult {
    pub line: usize,
    pub name: String,
    pub action: &'static str,
    pub error: Option<String>,
}

pub async fn commit(
    State(state): State<AppState>,
    AdminUser(claims): AdminUser,
    Json(input): Json<CommitInput>,
) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Importacao).await?;
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Catalogo).await?;
    if input.rows.is_empty() || input.rows.len() > MAX_ROWS {
        return Err(AppError::BadRequest(format!("envie de 1 a {MAX_ROWS} linhas")));
    }
    if !matches!(input.on_duplicate.as_str(), "ignorar" | "atualizar" | "somar_estoque") {
        return Err(AppError::BadRequest("on_duplicate inválido".to_string()));
    }
    // Transação única: a pré-visualização (dry_run) é o mesmo código com rollback.
    let mut tx = tenant::tenant_tx(&state.pool, &claims.tenant_id).await?;
    sqlx::query("SELECT set_config('app.stock_reason', $1, true)")
        .bind(format!("importacao: {}", input.filename.chars().take(80).collect::<String>()))
        .execute(&mut *tx)
        .await?;
    let mut results = Vec::new();
    for (index, row) in input.rows.iter().enumerate() {
        let line = index + 1;
        let get = |k: &str| row.get(k).map(|s| s.trim()).filter(|s| !s.is_empty());
        let name = get("name").unwrap_or("").to_string();
        let mut fail = |error: &str| results.push(RowResult { line, name: name.clone(), action: "erro", error: Some(error.to_string()) });
        if name.is_empty() || name.chars().count() > 200 {
            fail("nome ausente ou longo demais");
            continue;
        }
        let price = match get("price").map(number) {
            Some(Some(v)) if v >= 0.0 => Some(v),
            Some(_) => { fail("preço inválido"); continue }
            None => None,
        };
        let quantity = match get("quantity").map(number) {
            Some(Some(v)) if v >= 0.0 => Some(v.round() as i64),
            Some(_) => { fail("quantidade inválida"); continue }
            None => None,
        };
        let cost = match get("cost_price").map(number) {
            Some(Some(v)) if v >= 0.0 => Some(v),
            Some(_) => { fail("custo inválido"); continue }
            None => None,
        };
        let barcode = get("barcode").map(str::to_string);
        let existing: Option<(String, String)> = sqlx::query_as(
            "SELECT id, origin_type FROM products WHERE tenant_id = $1 AND (($2::text IS NOT NULL AND barcode = $2) OR lower(name) = lower($3)) \
             ORDER BY (barcode = $2) DESC NULLS LAST LIMIT 1",
        )
        .bind(&claims.tenant_id)
        .bind(&barcode)
        .bind(&name)
        .fetch_optional(&mut *tx)
        .await?;
        if existing.is_some() && input.on_duplicate == "ignorar" {
            results.push(RowResult { line, name, action: "ignorado", error: Some("já cadastrado".to_string()) });
            continue;
        }
        if existing.is_none() && price.is_none() {
            fail("produto novo precisa de preço");
            continue;
        }
        let category_id: Option<String> = match get("category") {
            Some(category) => {
                let found: Option<(String,)> = sqlx::query_as("SELECT id FROM categories WHERE tenant_id = $1 AND lower(name) = lower($2)")
                    .bind(&claims.tenant_id)
                    .bind(category)
                    .fetch_optional(&mut *tx)
                    .await?;
                Some(match found {
                    Some((id,)) => id,
                    None => {
                        let id = Uuid::new_v4().to_string();
                        sqlx::query("INSERT INTO categories (id, tenant_id, name) VALUES ($1, $2, $3)")
                            .bind(&id)
                            .bind(&claims.tenant_id)
                            .bind(category)
                            .execute(&mut *tx)
                            .await?;
                        id
                    }
                })
            }
            None => None,
        };
        match existing {
            Some((id, origin)) => {
                if origin != "manual" {
                    fail("produto de ficha técnica não é alterado por importação");
                    continue;
                }
                let add = input.on_duplicate == "somar_estoque";
                sqlx::query(
                    "UPDATE products SET price = CASE WHEN $3 THEN price ELSE COALESCE($4, price) END, \
                       quantity = CASE WHEN $3 THEN quantity + COALESCE($5, 0) ELSE COALESCE($5, quantity) END, \
                       cost_price = COALESCE($6, cost_price), description = CASE WHEN $3 THEN description ELSE COALESCE($7, description) END, \
                       category_id = COALESCE($8, category_id), barcode = COALESCE(barcode, $9) \
                     WHERE tenant_id = $1 AND id = $2",
                )
                .bind(&claims.tenant_id)
                .bind(&id)
                .bind(add)
                .bind(price)
                .bind(quantity)
                .bind(cost)
                .bind(get("description"))
                .bind(&category_id)
                .bind(&barcode)
                .execute(&mut *tx)
                .await?;
                results.push(RowResult { line, name, action: if add { "estoque_somado" } else { "atualizado" }, error: None });
            }
            None => {
                sqlx::query(
                    "INSERT INTO products (id, tenant_id, name, description, price, quantity, category_id, active, cost_price, barcode) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8, $9)",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(&claims.tenant_id)
                .bind(&name)
                .bind(get("description"))
                .bind(price.unwrap_or(0.0))
                .bind(quantity.unwrap_or(0))
                .bind(&category_id)
                .bind(cost)
                .bind(&barcode)
                .execute(&mut *tx)
                .await?;
                results.push(RowResult { line, name, action: "criado", error: None });
            }
        }
    }
    let count = |a: &[&str]| results.iter().filter(|r| a.contains(&r.action)).count() as i32;
    let (created, updated, skipped) = (count(&["criado"]), count(&["atualizado", "estoque_somado"]), count(&["ignorado"]));
    let errors: Vec<&RowResult> = results.iter().filter(|r| r.action == "erro").collect();
    if input.dry_run {
        tx.rollback().await?;
    } else {
        sqlx::query(
            "INSERT INTO import_batches (tenant_id, source, filename, total, created, updated, skipped, errors) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&claims.tenant_id)
        .bind(&input.source)
        .bind(&input.filename)
        .bind(input.rows.len() as i32)
        .bind(created)
        .bind(updated)
        .bind(skipped)
        .bind(json!(errors))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(Json(json!({ "dry_run": input.dry_run, "total": input.rows.len(), "created": created, "updated": updated, "skipped": skipped, "errors": errors.len(), "rows": results })))
}

pub async fn history(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    let out: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM (SELECT * FROM import_batches WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 20) q",
    )
    .bind(&claims.tenant_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(out))
}

// ───────────────────────── Cadastro por IA ─────────────────────────

const PROMPT: &str = "Você cadastra produtos de uma loja brasileira. Analise a foto e responda SOMENTE um JSON: \
{\"name\": string, \"description\": string, \"category\": string, \"tags\": string[], \"attributes\": object}. \
Em português. Não invente marca, preço ou especificação que não esteja visível.";

/// Provedor de desenvolvimento: não analisa a imagem, só aproveita o nome do arquivo.
pub fn simulated_suggestion(filename: &str) -> Value {
    let stem = filename.rsplit_once('.').map(|(s, _)| s).unwrap_or(filename);
    let name: String = stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = name.to_lowercase();
    let category = [("Bebidas", ["suco", "refri", "agua", "cerveja"]), ("Lanches", ["burger", "hamburg", "pizza", "lanche"]),
        ("Roupas", ["camisa", "camiseta", "calca", "vestido"]), ("Eletrônicos", ["fone", "cabo", "celular", "carregador"])]
        .iter()
        .find(|(_, keys)| keys.iter().any(|k| lower.contains(k)))
        .map(|(c, _)| *c)
        .unwrap_or("Geral");
    json!({ "name": if name.is_empty() { "Novo produto".to_string() } else { name },
            "description": "Sugestão SIMULADA (nenhum modelo de IA analisou a imagem). Revise antes de salvar.",
            "category": category, "tags": [category.to_lowercase()], "attributes": {} })
}

fn extract_json(text: &str) -> Result<Value, AppError> {
    let start = text.find('{');
    let end = text.rfind('}');
    match (start, end) {
        (Some(a), Some(b)) if b > a => serde_json::from_str(&text[a..=b]).map_err(|_| AppError::BadRequest("a IA não devolveu um JSON válido".to_string())),
        _ => Err(AppError::BadRequest("a IA não devolveu um JSON válido".to_string())),
    }
}

async fn real_suggestion(state: &AppState, tenant_id: &str, i: &Integration, mime: &str, data: &str) -> Result<Value, AppError> {
    let provider = i.setting("provider").unwrap_or_else(|| "anthropic".to_string());
    let (request, pointer) = if provider == "anthropic" {
        let body = json!({
            "model": i.setting("model").unwrap_or_else(|| "claude-sonnet-5-5".to_string()), "max_tokens": 800,
            "messages": [{ "role": "user", "content": [
                { "type": "image", "source": { "type": "base64", "media_type": mime, "data": data } },
                { "type": "text", "text": PROMPT }] }]
        });
        (state.http.post("https://api.anthropic.com/v1/messages").header("x-api-key", i.secret("api_key")?).header("anthropic-version", "2023-06-01").json(&body), "/content/0/text")
    } else {
        // Compatível com OpenAI: inclui modelos locais (Ollama em http://host.docker.internal:11434/v1).
        let body = json!({
            "model": i.required_setting("model")?,
            "messages": [{ "role": "user", "content": [
                { "type": "text", "text": PROMPT },
                { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{data}") } }] }]
        });
        let mut r = state.http.post(format!("{}/chat/completions", i.required_setting("base_url")?.trim_end_matches('/'))).json(&body);
        if let Some(k) = i.secret_opt("api_key") {
            r = r.bearer_auth(k);
        }
        (r.timeout(std::time::Duration::from_secs(120)), "/choices/0/message/content")
    };
    let out = integrations::call_json(&state.pool, Some(tenant_id), i, "sugerir_produto", json!({ "mime": mime }), request).await?;
    extract_json(out.pointer(pointer).and_then(|v| v.as_str()).unwrap_or(""))
}

pub async fn ai_product_suggestion(State(state): State<AppState>, AdminUser(claims): AdminUser, multipart: Multipart) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Importacao).await?;
    let i = integrations::require(&state.pool, Some(&claims.tenant_id), "ia").await?;
    let (filename, mime, bytes) = read_upload(multipart).await?;
    if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") || bytes.len() > 5 * 1024 * 1024 {
        return Err(AppError::BadRequest("envie uma imagem JPG, PNG ou WebP de até 5 MB".to_string()));
    }
    let suggestion = if i.mode == Mode::Simulado {
        let s = simulated_suggestion(&filename);
        integrations::log(&state.pool, Some(&claims.tenant_id), &i, "out", "sugerir_produto", json!({ "arquivo": filename }), Ok(&s)).await;
        s
    } else {
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        real_suggestion(&state, &claims.tenant_id, &i, &mime, &data).await?
    };
    Ok(Json(json!({ "simulated": i.mode == Mode::Simulado, "suggestion": suggestion })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazilian_and_us_numbers() {
        assert_eq!(number("R$ 1.234,56"), Some(1234.56));
        assert_eq!(number("1,234.56"), Some(1234.56));
        assert_eq!(number("12,5"), Some(12.5));
        assert_eq!(number("12.50"), Some(12.5));
        assert_eq!(number("abc"), None);
    }

    #[test]
    fn detects_semicolon_with_decimal_comma() {
        let rows = parse_delimited("nome;preco;qtd\nSuco;8,50;3\n").unwrap();
        assert_eq!(rows[1], vec!["Suco", "8,50", "3"]);
        let map = suggest_mapping(&rows[0]);
        assert_eq!(map["name"], 0);
        assert_eq!(map["price"], 1);
        assert_eq!(map["quantity"], 2);
    }

    #[test]
    fn reads_nfe_items() {
        let rows = parse_nfe("<nfeProc><det><prod><cProd>7</cProd><cEAN>SEM GTIN</cEAN><xProd>Arroz &amp; Feijão</xProd><qCom>10.0000</qCom><vUnCom>5.50</vUnCom></prod></det></nfeProc>").unwrap();
        assert_eq!(rows[1][0], "Arroz & Feijão");
        assert_eq!(rows[1][4], "");
        assert_eq!(number(&rows[1][2]), Some(10.0));
    }
}

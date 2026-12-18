//! MCP (Model Context Protocol) da Servitrine.
//!
//! Transporte "Streamable HTTP" em `POST /mcp` (JSON-RPC 2.0). Para clientes
//! que só falam stdio há a ponte `mcp/stdio.mjs`. Cada token pertence a UMA
//! loja, tem escopos, pode expirar/ser revogado e tudo é auditado. Operações
//! que alteram dados exigem confirmação em duas etapas.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::{AdminOrCozinhaUser, AdminUser, Claims};
use crate::error::AppError;
use crate::features::{self, Feature};
use crate::routes::operations;
use crate::state::AppState;
use crate::tenant;

pub const SCOPES: [&str; 13] = [
    "loja:ler", "pedidos:ler", "pedidos:escrever", "vendas:ler", "vendas:escrever", "produtos:ler", "produtos:escrever",
    "estoque:ler", "estoque:escrever", "clientes:ler", "clientes:contato", "entregas:ler", "equipe:ler",
];

struct Tool {
    name: &'static str,
    scope: &'static str,
    sensitive: bool,
    description: &'static str,
    /// (nome, tipo JSON, descrição, obrigatório)
    args: &'static [(&'static str, &'static str, &'static str, bool)],
}

const TOOLS: &[Tool] = &[
    Tool { name: "resumo_loja", scope: "loja:ler", sensitive: false, description: "Visão geral: pedidos pendentes, vendas de hoje e estoque baixo.", args: &[] },
    Tool { name: "listar_pedidos", scope: "pedidos:ler", sensitive: false, description: "Pedidos recentes. status: um status ou \"pendentes\" (tudo em aberto).", args: &[("status", "string", "filtro", false), ("limite", "integer", "até 100", false)] },
    Tool { name: "detalhes_pedido", scope: "pedidos:ler", sensitive: false, description: "Um pedido com itens.", args: &[("pedido_id", "string", "id do pedido", true)] },
    Tool { name: "resumo_vendas", scope: "vendas:ler", sensitive: false, description: "Faturamento, ticket médio, formas de pagamento e produtos mais vendidos no período (pedidos pagos).", args: &[("de", "string", "AAAA-MM-DD (padrão: 30 dias atrás)", false), ("ate", "string", "AAAA-MM-DD (padrão: hoje)", false)] },
    Tool { name: "listar_produtos", scope: "produtos:ler", sensitive: false, description: "Catálogo da loja.", args: &[("busca", "string", "parte do nome", false)] },
    Tool { name: "estoque_baixo", scope: "estoque:ler", sensitive: false, description: "Produtos no estoque mínimo ou zerados.", args: &[] },
    Tool { name: "listar_clientes", scope: "clientes:ler", sensitive: false, description: "Clientes com ticket médio, frequência, última compra e segmento.", args: &[("segmento", "string", "todos|recorrentes|inativos|novos|alto_ticket", false)] },
    Tool { name: "listar_entregas", scope: "entregas:ler", sensitive: false, description: "Entregas terceirizadas e envios.", args: &[] },
    Tool { name: "listar_funcionarios", scope: "equipe:ler", sensitive: false, description: "Motoboys, vendedores e cozinha.", args: &[] },
    Tool { name: "montar_carrinho", scope: "vendas:escrever", sensitive: false, description: "Calcula um carrinho com preço e estoque atuais, sem gravar nada.", args: &[("itens", "array", "[{produto_id, quantidade}]", true)] },
    Tool { name: "fechar_pedido", scope: "vendas:escrever", sensitive: true, description: "Cria o pedido (retirada, pagamento pendente) a partir de um carrinho.", args: &[("itens", "array", "[{produto_id, quantidade}]", true), ("cliente_nome", "string", "nome", true), ("cliente_whatsapp", "string", "com DDD", true), ("pagamento", "string", "pix|cartao|dinheiro", true)] },
    Tool { name: "atualizar_status_pedido", scope: "pedidos:escrever", sensitive: true, description: "Avança o pedido no fluxo (montando_pedido, pedido_pronto, retiradas, entregas, concluido).", args: &[("pedido_id", "string", "id", true), ("status", "string", "novo status", true), ("pagamento_confirmado", "boolean", "para concluir pedido não pago", false)] },
    Tool { name: "cancelar_pedido", scope: "pedidos:escrever", sensitive: true, description: "Cancela um pedido.", args: &[("pedido_id", "string", "id", true), ("justificativa", "string", "motivo", true)] },
    Tool { name: "ajustar_estoque", scope: "estoque:escrever", sensitive: true, description: "Define a quantidade em estoque de um produto.", args: &[("produto_id", "string", "id", true), ("nova_quantidade", "integer", ">= 0", true), ("motivo", "string", "motivo", true)] },
    Tool { name: "criar_produto", scope: "produtos:escrever", sensitive: true, description: "Cadastra um produto.", args: &[("nome", "string", "nome", true), ("preco", "number", "R$", true), ("quantidade", "integer", "estoque inicial", true), ("descricao", "string", "descrição", false)] },
    Tool { name: "atualizar_preco", scope: "produtos:escrever", sensitive: true, description: "Altera o preço de um produto.", args: &[("produto_id", "string", "id", true), ("preco", "number", "R$", true)] },
];

fn schema(tool: &Tool) -> Value {
    let props: serde_json::Map<String, Value> = tool
        .args
        .iter()
        .map(|(n, t, d, _)| {
            let mut p = json!({ "type": t, "description": d });
            if *t == "array" {
                p["items"] = json!({ "type": "object", "properties": { "produto_id": { "type": "string" }, "quantidade": { "type": "integer" } } });
            }
            (n.to_string(), p)
        })
        .collect();
    let required: Vec<&str> = tool.args.iter().filter(|a| a.3).map(|a| a.0).collect();
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn tool_list(scopes: &[String]) -> Vec<Value> {
    let mut out: Vec<Value> = TOOLS
        .iter()
        .filter(|t| scopes.iter().any(|s| s == t.scope))
        .map(|t| {
            json!({ "name": t.name, "description": if t.sensitive { format!("{} Exige confirmação.", t.description) } else { t.description.to_string() },
                    "inputSchema": schema(t), "annotations": { "readOnlyHint": !t.scope.ends_with(":escrever"), "destructiveHint": t.sensitive } })
        })
        .collect();
    if TOOLS.iter().any(|t| t.sensitive && scopes.iter().any(|s| s == t.scope)) {
        out.push(json!({ "name": "confirmar_operacao", "description": "Executa uma operação pendente. Só chame depois que o usuário autorizar explicitamente.",
            "inputSchema": { "type": "object", "properties": { "confirmacao_id": { "type": "string" } }, "required": ["confirmacao_id"] },
            "annotations": { "readOnlyHint": false, "destructiveHint": true } }));
    }
    out
}

// ───────────────────────── Tokens (painel da loja) ─────────────────────────

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn new_token() -> String {
    let mut rng = rand::thread_rng();
    let body: String = (0..40).map(|_| rng.sample(rand::distributions::Alphanumeric) as char).collect();
    format!("rsl_mcp_{body}")
}

pub async fn list_tokens(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Mcp).await?;
    let tokens: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM (SELECT id, name, authorized_person, token_prefix, scopes, expires_at, revoked_at, last_used_at, created_at \
         FROM mcp_tokens WHERE tenant_id = $1 ORDER BY created_at DESC) q",
    )
    .bind(&claims.tenant_id)
    .fetch_one(&state.pool)
    .await?;
    let url = format!("{}/mcp", state.backend_public_url.trim_end_matches('/'));
    Ok(Json(json!({ "tokens": tokens, "available_scopes": SCOPES, "url": url })))
}

#[derive(Debug, Deserialize)]
pub struct TokenInput {
    pub name: String,
    pub authorized_person: String,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_in_days: Option<i64>,
}

pub async fn create_token(State(state): State<AppState>, AdminUser(claims): AdminUser, Json(input): Json<TokenInput>) -> Result<Json<Value>, AppError> {
    features::require_feature(&state.pool, &claims.tenant_id, Feature::Mcp).await?;
    if input.name.trim().is_empty() || input.authorized_person.trim().is_empty() {
        return Err(AppError::BadRequest("informe o nome da conexão e quem está autorizado".to_string()));
    }
    if input.scopes.is_empty() || input.scopes.iter().any(|s| !SCOPES.contains(&s.as_str())) {
        return Err(AppError::BadRequest("escolha ao menos uma permissão válida".to_string()));
    }
    let days = input.expires_in_days.unwrap_or(90);
    if !(1..=365).contains(&days) {
        return Err(AppError::BadRequest("validade entre 1 e 365 dias".to_string()));
    }
    let token = new_token();
    sqlx::query(
        "INSERT INTO mcp_tokens (tenant_id, name, authorized_person, token_hash, token_prefix, scopes, created_by, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8))",
    )
    .bind(&claims.tenant_id)
    .bind(input.name.trim())
    .bind(input.authorized_person.trim())
    .bind(hash_token(&token))
    .bind(&token[..14])
    .bind(&input.scopes)
    .bind(&claims.sub)
    .bind(days as i32)
    .execute(&state.pool)
    .await?;
    // O valor completo só aparece nesta resposta.
    Ok(Json(json!({ "token": token })))
}

pub async fn revoke_token(State(state): State<AppState>, AdminUser(claims): AdminUser, Path(id): Path<String>) -> Result<Json<Value>, AppError> {
    let done = sqlx::query("UPDATE mcp_tokens SET revoked_at = now() WHERE tenant_id = $1 AND id = $2 AND revoked_at IS NULL")
        .bind(&claims.tenant_id)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("conexão não encontrada".to_string()));
    }
    list_tokens(State(state), AdminUser(claims)).await
}

pub async fn audit(State(state): State<AppState>, AdminUser(claims): AdminUser) -> Result<Json<Value>, AppError> {
    let out: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM (SELECT a.id, a.tool, a.args, a.ok, a.error, a.created_at, t.name AS token_name, t.authorized_person \
         FROM mcp_audit a JOIN mcp_tokens t ON t.id = a.token_id WHERE a.tenant_id = $1 ORDER BY a.created_at DESC LIMIT 100) q",
    )
    .bind(&claims.tenant_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(out))
}

// ───────────────────────── Protocolo ─────────────────────────

struct Session {
    token_id: String,
    tenant_id: String,
    person: String,
    scopes: Vec<String>,
}

impl Session {
    fn claims(&self) -> Claims {
        Claims { sub: format!("mcp:{}", self.token_id), tenant_id: self.tenant_id.clone(), role: "admin".to_string(), name: self.person.clone(), exp: 0 }
    }
    fn has(&self, scope: &str) -> bool {
        self.scopes.iter().any(|s| s == scope)
    }
}

async fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<Session, AppError> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Unauthorized("token MCP ausente".to_string()))?;
    let row: Option<(String, String, String, Vec<String>)> = sqlx::query_as(
        "UPDATE mcp_tokens SET last_used_at = now() WHERE token_hash = $1 AND revoked_at IS NULL \
         AND (expires_at IS NULL OR expires_at > now()) RETURNING id, tenant_id, authorized_person, scopes",
    )
    .bind(hash_token(token.trim()))
    .fetch_optional(&state.pool)
    .await?;
    let (token_id, tenant_id, person, scopes) = row.ok_or_else(|| AppError::Unauthorized("token MCP inválido, expirado ou revogado".to_string()))?;
    tenant::ensure_tenant_active(&state.pool, &tenant_id, &Method::GET).await?;
    features::require_feature(&state.pool, &tenant_id, Feature::Mcp).await?;
    Ok(Session { token_id, tenant_id, person, scopes })
}

fn origin_allowed(headers: &HeaderMap) -> bool {
    match headers.get(axum::http::header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => ["http://localhost", "http://127.0.0.1", "https://chatgpt.com", "https://chat.openai.com", "https://claude.ai"]
            .iter()
            .any(|p| o == *p || o.starts_with(&format!("{p}:"))),
    }
}

fn rpc_result(id: Value, result: Value) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

fn rpc_error(id: Value, code: i32, message: &str) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })).into_response()
}

fn text_result(value: &Value, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(value).unwrap_or_default() }], "isError": is_error })
}

pub async fn endpoint(State(state): State<AppState>, headers: HeaderMap, Json(message): Json<Value>) -> Response {
    if !origin_allowed(&headers) {
        return (StatusCode::FORBIDDEN, "origem não permitida").into_response();
    }
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let Some(id) = id else {
        // Notificações (ex.: notifications/initialized) não têm resposta.
        return StatusCode::ACCEPTED.into_response();
    };
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "initialize" => rpc_result(id, json!({
            "protocolVersion": params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "servitrine", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Gestão de uma loja Servitrine. Antes de confirmar_operacao, mostre o resumo ao usuário e peça autorização explícita."
        })),
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tool_list(&session.scopes) })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let outcome = call(&state, &session, &name, &args).await;
            let (ok, error) = match &outcome {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.message().to_string())),
            };
            if let Err(e) = sqlx::query("INSERT INTO mcp_audit (tenant_id, token_id, tool, args, ok, error) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(&session.tenant_id)
                .bind(&session.token_id)
                .bind(&name)
                .bind(&args)
                .bind(ok)
                .bind(&error)
                .execute(&state.pool)
                .await
            {
                tracing::error!("mcp audit failed: {e}");
            }
            match outcome {
                Ok(v) => rpc_result(id, text_result(&v, false)),
                Err(e) => rpc_result(id, text_result(&json!({ "erro": e.message() }), true)),
            }
        }
        _ => rpc_error(id, -32601, "método não suportado"),
    }
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, AppError> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest(format!("argumento obrigatório: {key}")))
}

async fn call(state: &AppState, session: &Session, name: &str, args: &Value) -> Result<Value, AppError> {
    if name == "confirmar_operacao" {
        let confirmation = arg(args, "confirmacao_id")?;
        // Marca como usada antes de executar: uma confirmação nunca roda duas vezes.
        let row: Option<(String, Value)> = sqlx::query_as(
            "UPDATE mcp_confirmations SET used_at = now() WHERE id = $1 AND token_id = $2 AND used_at IS NULL AND expires_at > now() RETURNING tool, args",
        )
        .bind(confirmation)
        .bind(&session.token_id)
        .fetch_optional(&state.pool)
        .await?;
        let (tool, stored) = row.ok_or_else(|| AppError::BadRequest("confirmação inválida, expirada ou já usada".to_string()))?;
        let found = TOOLS.iter().find(|t| t.name == tool).ok_or_else(|| AppError::NotFound("ferramenta desconhecida".to_string()))?;
        if !session.has(found.scope) {
            return Err(AppError::Forbidden("permissão revogada".to_string()));
        }
        tenant::ensure_tenant_active(&state.pool, &session.tenant_id, &Method::POST).await?;
        return execute(state, session, found.name, &stored).await;
    }
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| AppError::NotFound(format!("ferramenta desconhecida: {name}")))?;
    if !session.has(tool.scope) {
        return Err(AppError::Forbidden(format!("este token não tem a permissão {}", tool.scope)));
    }
    for (key, _, _, required) in tool.args {
        if *required && args.get(*key).map(Value::is_null).unwrap_or(true) {
            return Err(AppError::BadRequest(format!("argumento obrigatório: {key}")));
        }
    }
    if !tool.sensitive {
        return execute(state, session, tool.name, args).await;
    }
    let mut summary = format!("{} — {}", tool.description, args);
    if name == "fechar_pedido" {
        summary = format!("Criar pedido: {}", cart(state, &session.tenant_id, args).await?);
    }
    let id: String = sqlx::query_scalar(
        "INSERT INTO mcp_confirmations (token_id, tool, args, summary, expires_at) VALUES ($1, $2, $3, $4, now() + interval '5 minutes') RETURNING id",
    )
    .bind(&session.token_id)
    .bind(name)
    .bind(args)
    .bind(&summary)
    .fetch_one(&state.pool)
    .await?;
    Ok(json!({ "confirmacao_necessaria": true, "confirmacao_id": id, "expira_em_minutos": 5, "resumo": summary,
               "instrucao": "Mostre o resumo ao usuário; só chame confirmar_operacao se ele autorizar." }))
}

async fn query_json(state: &AppState, sql: &str, binds: &[&str]) -> Result<Value, AppError> {
    let wrapped = format!("SELECT COALESCE(jsonb_agg(to_jsonb(q)), '[]'::jsonb) FROM ({sql}) q");
    let mut query = sqlx::query_scalar::<_, Value>(&wrapped);
    for b in binds {
        query = query.bind(b.to_string());
    }
    Ok(query.fetch_one(&state.pool).await?)
}

async fn cart(state: &AppState, tenant_id: &str, args: &Value) -> Result<Value, AppError> {
    let items = args.get("itens").and_then(|v| v.as_array()).filter(|a| !a.is_empty() && a.len() <= 50)
        .ok_or_else(|| AppError::BadRequest("itens: lista de 1 a 50 {produto_id, quantidade}".to_string()))?;
    let mut lines = Vec::new();
    let mut total = 0.0;
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let id = arg(item, "produto_id")?;
        let quantity = item.get("quantidade").and_then(|v| v.as_i64()).filter(|q| *q > 0 && *q <= 1000)
            .ok_or_else(|| AppError::BadRequest("quantidade inválida".to_string()))?;
        if !seen.insert(id.to_string()) {
            return Err(AppError::BadRequest("produto repetido no carrinho".to_string()));
        }
        let row: Option<(String, f64, i64)> = sqlx::query_as("SELECT name, price, quantity FROM products WHERE tenant_id = $1 AND id = $2 AND active = 1")
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
        let (name, price, stock) = row.ok_or_else(|| AppError::NotFound(format!("produto {id} não encontrado")))?;
        if stock < quantity {
            return Err(AppError::BadRequest(format!("estoque insuficiente de {name} (disponível {stock})")));
        }
        total += price * quantity as f64;
        lines.push(json!({ "produto_id": id, "nome": name, "preco": price, "quantidade": quantity }));
    }
    Ok(json!({ "itens": lines, "total": (total * 100.0_f64).round() / 100.0 }))
}

async fn create_order(state: &AppState, tenant_id: &str, args: &Value) -> Result<Value, AppError> {
    let name = arg(args, "cliente_nome")?;
    let phone = crate::whatsapp::digits_only(arg(args, "cliente_whatsapp")?);
    let payment = arg(args, "pagamento")?;
    if phone.len() < 10 || !matches!(payment, "pix" | "cartao" | "dinheiro") {
        return Err(AppError::BadRequest("whatsapp com DDD e pagamento pix|cartao|dinheiro".to_string()));
    }
    let basket = cart(state, tenant_id, args).await?;
    let total = basket["total"].as_f64().unwrap_or(0.0);
    let mut tx = tenant::tenant_tx(&state.pool, tenant_id).await?;
    let existing: Option<(String,)> = sqlx::query_as("SELECT id FROM customers WHERE tenant_id = $1 AND whatsapp = $2 LIMIT 1")
        .bind(tenant_id).bind(&phone).fetch_optional(&mut *tx).await?;
    let customer = match existing {
        Some((id,)) => id,
        None => {
            let id = Uuid::new_v4().to_string();
            sqlx::query("INSERT INTO customers (id, tenant_id, name, whatsapp) VALUES ($1, $2, $3, $4)")
                .bind(&id).bind(tenant_id).bind(name).bind(&phone).execute(&mut *tx).await?;
            id
        }
    };
    let order_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO orders (id, tenant_id, customer_id, customer_name, customer_whatsapp, delivery_type, payment_method, total, canal) \
         VALUES ($1, $2, $3, $4, $5, 'retirada', $6, $7, 'mcp')",
    )
    .bind(&order_id).bind(tenant_id).bind(&customer).bind(name).bind(&phone).bind(payment).bind(total)
    .execute(&mut *tx).await?;
    for line in basket["itens"].as_array().into_iter().flatten() {
        sqlx::query("INSERT INTO order_items (id, tenant_id, order_id, product_id, product_name, unit_price, quantity) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(Uuid::new_v4().to_string()).bind(tenant_id).bind(&order_id)
            .bind(line["produto_id"].as_str()).bind(line["nome"].as_str()).bind(line["preco"].as_f64()).bind(line["quantidade"].as_i64())
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(json!({ "pedido_id": order_id, "total": total, "status": "pendente", "pagamento": "pendente" }))
}

fn mask(phone: &str) -> String {
    let n = phone.len();
    if n <= 4 { "****".to_string() } else { format!("{}****", &phone[..n - 4]) }
}

fn mask_field(value: &mut Value, key: &str) {
    if let Some(list) = value.as_array_mut() {
        for item in list {
            if let Some(p) = item.get(key).and_then(|v| v.as_str()).map(mask) {
                item[key] = Value::String(p);
            }
        }
    }
}

async fn execute(state: &AppState, session: &Session, name: &str, args: &Value) -> Result<Value, AppError> {
    let t = session.tenant_id.as_str();
    match name {
        "resumo_loja" => Ok(query_json(
            state,
            "SELECT tn.name AS loja, tn.slug, \
              (SELECT COUNT(*) FROM orders o WHERE o.tenant_id = tn.id AND o.status NOT IN ('concluido','cancelado')) AS pedidos_pendentes, \
              (SELECT COUNT(*) FROM orders o WHERE o.tenant_id = tn.id AND o.created_at::timestamptz::date = current_date AND o.status <> 'cancelado') AS pedidos_hoje, \
              (SELECT COALESCE(SUM(total),0) FROM orders o WHERE o.tenant_id = tn.id AND o.payment_status = 'pago' AND o.created_at::timestamptz::date = current_date) AS faturado_hoje, \
              (SELECT COUNT(*) FROM products p WHERE p.tenant_id = tn.id AND p.active = 1 AND p.quantity <= COALESCE(p.low_stock_threshold,0)) AS produtos_estoque_baixo \
             FROM tenants tn WHERE tn.id = $1",
            &[t],
        )
        .await?[0].clone()),
        "listar_pedidos" => {
            let status = args.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args.get("limite").and_then(|v| v.as_i64()).unwrap_or(20).clamp(1, 100).to_string();
            let mut out = query_json(
                state,
                "SELECT id, customer_name, customer_whatsapp, status, payment_status, payment_method, delivery_type, total, canal, created_at FROM orders \
                 WHERE tenant_id = $1 AND ($2 = '' OR status = $2 OR ($2 = 'pendentes' AND status NOT IN ('concluido','cancelado'))) \
                 ORDER BY created_at DESC LIMIT $3::int",
                &[t, status, &limit],
            )
            .await?;
            if !session.has("clientes:contato") {
                mask_field(&mut out, "customer_whatsapp");
            }
            Ok(out)
        }
        "detalhes_pedido" => {
            let id = arg(args, "pedido_id")?;
            let mut tx = tenant::tenant_tx(&state.pool, t).await?;
            let order = crate::orders_common::fetch_order_dto(&mut tx, t, id).await?.ok_or_else(|| AppError::NotFound("pedido não encontrado".to_string()))?;
            let mut v = serde_json::to_value(order).map_err(|e| AppError::Internal(e.to_string()))?;
            if !session.has("clientes:contato") {
                if let Some(p) = v["customer_whatsapp"].as_str().map(mask) {
                    v["customer_whatsapp"] = Value::String(p);
                }
                v["address"] = Value::Null;
            }
            for secret in ["pix_qr_base64", "pix_copia_cola", "pix_payment_id", "card_payment_link_url", "card_payment_charge_id"] {
                if let Some(o) = v.as_object_mut() {
                    o.remove(secret);
                }
            }
            Ok(v)
        }
        "resumo_vendas" => {
            let today = chrono::Utc::now().date_naive();
            let date = |key: &str, fallback: chrono::NaiveDate| -> Result<String, AppError> {
                match args.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    Some(s) => chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.to_string()).map_err(|_| AppError::BadRequest(format!("{key}: use AAAA-MM-DD"))),
                    None => Ok(fallback.to_string()),
                }
            };
            let (from, to) = (date("de", today - chrono::Duration::days(30))?, date("ate", today)?);
            let paid = "tenant_id = $1 AND payment_status = 'pago' AND status <> 'cancelado' AND created_at::timestamptz::date BETWEEN $2::date AND $3::date";
            let totals = query_json(state, &format!("SELECT COUNT(*) AS pedidos, COALESCE(SUM(total),0) AS faturamento, COALESCE(AVG(total),0) AS ticket_medio FROM orders WHERE {paid}"), &[t, &from, &to]).await?;
            let methods = query_json(state, &format!("SELECT payment_method, COUNT(*) AS pedidos, SUM(total) AS total FROM orders WHERE {paid} GROUP BY 1"), &[t, &from, &to]).await?;
            let top = query_json(
                state,
                &format!("SELECT i.product_name, SUM(i.quantity) AS quantidade, SUM(i.quantity * i.unit_price) AS total FROM order_items i WHERE i.tenant_id = $1 AND i.order_id IN (SELECT id FROM orders WHERE {paid}) GROUP BY 1 ORDER BY 2 DESC LIMIT 10"),
                &[t, &from, &to],
            )
            .await?;
            Ok(json!({ "de": from, "ate": to, "totais": totals[0], "por_pagamento": methods, "mais_vendidos": top }))
        }
        "listar_produtos" => {
            let search = args.get("busca").and_then(|v| v.as_str()).unwrap_or("");
            query_json(state, "SELECT id, name, price, quantity, active, barcode FROM products WHERE tenant_id = $1 AND ($2 = '' OR position(lower($2) in lower(name)) > 0) ORDER BY name LIMIT 200", &[t, search]).await
        }
        "estoque_baixo" => query_json(state, "SELECT id, name, quantity, low_stock_threshold FROM products WHERE tenant_id = $1 AND active = 1 AND quantity <= COALESCE(low_stock_threshold,0) ORDER BY quantity LIMIT 200", &[t]).await,
        "listar_clientes" => {
            let segment = args.get("segmento").and_then(|v| v.as_str()).unwrap_or("todos");
            let all = operations::crm_customers(state, t).await?;
            let mut out = Value::Array(all.as_array().cloned().unwrap_or_default().into_iter().filter(|c| operations::in_audience(c, segment)).take(100).collect());
            if !session.has("clientes:contato") {
                mask_field(&mut out, "whatsapp");
            }
            Ok(out)
        }
        "listar_entregas" => {
            let deliveries = query_json(state, "SELECT id, order_id, status, courier, tracking_url, updated_at FROM deliveries WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50", &[t]).await?;
            let shipments = query_json(state, "SELECT id, order_id, carrier, service_name, status, tracking_code, price FROM shipments WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50", &[t]).await?;
            Ok(json!({ "entregas": deliveries, "envios": shipments }))
        }
        "listar_funcionarios" => query_json(
            state,
            "SELECT 'motoboy' AS funcao, name, active FROM motoboys WHERE tenant_id = $1 UNION ALL SELECT 'vendedor', name, active FROM vendedores WHERE tenant_id = $1 UNION ALL SELECT 'cozinha', name, active FROM cozinha_users WHERE tenant_id = $1",
            &[t],
        )
        .await,
        "montar_carrinho" => cart(state, t, args).await,
        "fechar_pedido" => create_order(state, t, args).await,
        "atualizar_status_pedido" => {
            let input = serde_json::from_value(json!({ "status": arg(args, "status")?, "payment_confirmed": args.get("pagamento_confirmado").and_then(|v| v.as_bool()) }))
                .map_err(|e| AppError::BadRequest(e.to_string()))?;
            let id = arg(args, "pedido_id")?.to_string();
            let Json(order) = crate::routes::admin::update_order_status(State(state.clone()), AdminOrCozinhaUser(session.claims()), Path(id), Json(input)).await?;
            Ok(json!({ "pedido_id": order.id, "status": order.status, "pagamento": order.payment_status }))
        }
        "cancelar_pedido" => {
            let input = serde_json::from_value(json!({ "reason": "Outro", "note": arg(args, "justificativa")? })).map_err(|e| AppError::BadRequest(e.to_string()))?;
            let id = arg(args, "pedido_id")?.to_string();
            let Json(order) = crate::routes::admin::cancel_order(State(state.clone()), AdminOrCozinhaUser(session.claims()), Path(id), Json(input)).await?;
            Ok(json!({ "pedido_id": order.id, "status": order.status }))
        }
        "ajustar_estoque" => {
            let input = operations::AdjustInput {
                product_id: arg(args, "produto_id")?.to_string(),
                new_quantity: args.get("nova_quantidade").and_then(|v| v.as_i64()).ok_or_else(|| AppError::BadRequest("nova_quantidade inteira".to_string()))?,
                reason: format!("MCP ({}): {}", session.person, arg(args, "motivo")?).chars().take(120).collect(),
            };
            operations::adjust_stock(state, t, &input).await
        }
        "criar_produto" => {
            let price = args.get("preco").and_then(|v| v.as_f64()).filter(|p| *p >= 0.0).ok_or_else(|| AppError::BadRequest("preco inválido".to_string()))?;
            let quantity = args.get("quantidade").and_then(|v| v.as_i64()).filter(|q| *q >= 0).ok_or_else(|| AppError::BadRequest("quantidade inválida".to_string()))?;
            let input = serde_json::from_value(json!({ "name": arg(args, "nome")?, "price": price, "quantity": quantity, "description": args.get("descricao").and_then(|v| v.as_str()) }))
                .map_err(|e| AppError::BadRequest(e.to_string()))?;
            let Json(p) = crate::routes::admin::create_product(State(state.clone()), AdminUser(session.claims()), Json(input)).await?;
            Ok(json!({ "produto_id": p.id, "nome": p.name }))
        }
        "atualizar_preco" => {
            let price = args.get("preco").and_then(|v| v.as_f64()).filter(|p| *p >= 0.0 && p.is_finite()).ok_or_else(|| AppError::BadRequest("preco inválido".to_string()))?;
            let row: Option<(String,)> = sqlx::query_as("UPDATE products SET price = $1 WHERE tenant_id = $2 AND id = $3 RETURNING name")
                .bind(price).bind(t).bind(arg(args, "produto_id")?).fetch_optional(&state.pool).await?;
            let (name,) = row.ok_or_else(|| AppError::NotFound("produto não encontrado".to_string()))?;
            Ok(json!({ "nome": name, "preco": price }))
        }
        other => Err(AppError::NotFound(format!("ferramenta desconhecida: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_filter_tools_and_confirmation_only_with_writes() {
        let read = tool_list(&["pedidos:ler".to_string()]);
        assert!(read.iter().all(|t| t["name"] != "confirmar_operacao" && t["name"] != "criar_produto"));
        let write = tool_list(&["produtos:escrever".to_string()]);
        assert!(write.iter().any(|t| t["name"] == "confirmar_operacao"));
    }

    #[test]
    fn every_tool_scope_exists_and_writes_that_persist_are_sensitive() {
        for t in TOOLS {
            assert!(SCOPES.contains(&t.scope), "{}", t.name);
            if t.scope.ends_with(":escrever") && t.name != "montar_carrinho" {
                assert!(t.sensitive, "{}", t.name);
            }
        }
    }

    #[test]
    fn origin_guard() {
        let mut h = HeaderMap::new();
        assert!(origin_allowed(&h));
        h.insert(axum::http::header::ORIGIN, "http://localhost:5173".parse().unwrap());
        assert!(origin_allowed(&h));
        h.insert(axum::http::header::ORIGIN, "http://localhost.evil.com".parse().unwrap());
        assert!(!origin_allowed(&h));
    }
}

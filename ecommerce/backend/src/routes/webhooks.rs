use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

use crate::mercadopago_link;
use crate::orders_common;
use crate::state::AppState;
use crate::tenant;
use crate::whatsapp;

// ---------------------------------------------------------------------
// WhatsApp Business (Meta Cloud API) — mensagens recebidas e status.
// ---------------------------------------------------------------------

/// Verificação do webhook exigida pela Meta (`hub.challenge`).
pub async fn whatsapp_verify(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<String, StatusCode> {
    let expected: Option<String> = sqlx::query_scalar(
        "SELECT secrets->>'verify_token' FROM platform_integrations WHERE code = 'whatsapp'",
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .flatten();
    match (expected.filter(|t| !t.is_empty()), q.get("hub.verify_token")) {
        (Some(t), Some(given)) if &t == given => Ok(q.get("hub.challenge").cloned().unwrap_or_default()),
        _ => Err(StatusCode::FORBIDDEN),
    }
}

fn meta_signature_ok(app_secret: &str, header: Option<&str>, body: &[u8]) -> bool {
    let Some(sig) = header.and_then(|h| h.strip_prefix("sha256=")).and_then(|h| hex::decode(h).ok()) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(app_secret.as_bytes()) else { return false };
    mac.update(body);
    mac.verify_slice(&sig).is_ok()
}

pub async fn whatsapp_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    let global: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT mode, secrets->>'app_secret' FROM platform_integrations WHERE code = 'whatsapp' AND enabled")
            .fetch_optional(&state.pool)
            .await
            .unwrap_or_default();
    let Some((mode, app_secret)) = global else { return StatusCode::NOT_FOUND };
    match app_secret.filter(|s| !s.is_empty()) {
        Some(secret) => {
            let header = headers.get("x-hub-signature-256").and_then(|v| v.to_str().ok());
            if !meta_signature_ok(&secret, header, &body) {
                return StatusCode::UNAUTHORIZED;
            }
        }
        // Modo real nunca aceita evento sem assinatura verificável.
        None if mode == "real" => return StatusCode::UNAUTHORIZED,
        None => {}
    }
    let Ok(payload) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST };
    let mut changes: Vec<Value> = Vec::new();
    if let Some(entries) = payload.get("entry").and_then(Value::as_array) {
        for entry in entries {
            if let Some(list) = entry.get("changes").and_then(Value::as_array) {
                changes.extend(list.iter().map(|c| c.get("value").cloned().unwrap_or(Value::Null)));
            }
        }
    }
    for value in &changes {
        if let Err(e) = handle_change(&state, value).await {
            tracing::warn!("whatsapp webhook handling failed: {e:?}");
        }
    }
    StatusCode::OK
}

/// `phone_number_id` configurado na loja; no simulador aceita a própria instância.
async fn resolve_store(state: &AppState, phone_number_id: &str) -> anyhow::Result<Option<(String, String)>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT t.id, t.whatsapp_instance FROM tenants t \
         LEFT JOIN tenant_integrations i ON i.tenant_id = t.id AND i.code = 'whatsapp' \
         WHERE i.config->>'phone_number_id' = $1 OR t.whatsapp_instance = $1 \
         ORDER BY (i.config->>'phone_number_id' = $1) DESC NULLS LAST LIMIT 1",
    )
    .bind(phone_number_id)
    .fetch_optional(&state.pool)
    .await?;
    Ok(row)
}

async fn handle_change(state: &AppState, value: &Value) -> anyhow::Result<()> {
    let number = value.pointer("/metadata/phone_number_id").and_then(|v| v.as_str()).unwrap_or("");
    let Some((tenant_id, instance)) = resolve_store(state, number).await? else {
        tracing::warn!("whatsapp webhook: nenhuma loja para o número {number}");
        return Ok(());
    };
    for status in value.get("statuses").and_then(|v| v.as_array()).into_iter().flatten() {
        let (Some(id), Some(s)) = (status.get("id").and_then(|v| v.as_str()), status.get("status").and_then(|v| v.as_str())) else {
            continue;
        };
        let local = match s {
            "delivered" => "entregue",
            "read" => "lida",
            "failed" => "falhou",
            _ => "enviada",
        };
        sqlx::query("UPDATE whatsapp_messages SET status = $1 WHERE tenant_id = $2 AND external_id = $3")
            .bind(local)
            .bind(&tenant_id)
            .bind(id)
            .execute(&state.pool)
            .await?;
    }
    let name = value.pointer("/contacts/0/profile/name").and_then(|v| v.as_str()).unwrap_or("");
    for msg in value.get("messages").and_then(|v| v.as_array()).into_iter().flatten() {
        let from = msg.get("from").and_then(|v| v.as_str()).unwrap_or("");
        let text = msg.pointer("/text/body").and_then(|v| v.as_str());
        let mut message = serde_json::json!({});
        if let Some(t) = text {
            message["conversation"] = Value::String(t.to_string());
        }
        if let Some(loc) = msg.get("location") {
            message["locationMessage"] = serde_json::json!({
                "degreesLatitude": loc.get("latitude"), "degreesLongitude": loc.get("longitude") });
        }
        if let Some(media_id) = msg.pointer("/audio/id").and_then(|v| v.as_str()) {
            if let Ok(Some(i)) = crate::integrations::load(&state.pool, Some(&tenant_id), "whatsapp").await {
                match whatsapp::download_media(state, &i, media_id).await {
                    Ok((b64, mime)) => {
                        message["audioMessage"] = serde_json::json!({ "mimetype": mime });
                        message["base64"] = Value::String(b64);
                    }
                    Err(e) => tracing::warn!("whatsapp: áudio não baixado: {}", e.message()),
                }
            }
        }
        sqlx::query(
            "INSERT INTO whatsapp_messages (tenant_id, instance, direction, phone, body, status, mode, external_id) \
             VALUES ($1, $2, 'in', $3, $4, 'recebida', \
                     COALESCE((SELECT mode FROM platform_integrations WHERE code = 'whatsapp'), 'simulado'), $5)",
        )
        .bind(&tenant_id)
        .bind(&instance)
        .bind(from)
        .bind(text.map(str::to_string).unwrap_or_else(|| format!("[{}]", msg.get("type").and_then(|v| v.as_str()).unwrap_or("mídia"))))
        .bind(msg.get("id").and_then(|v| v.as_str()))
        .execute(&state.pool)
        .await?;
        let info = serde_json::json!({ "Chat": format!("{from}@s.whatsapp.net"), "PushName": name, "IsFromMe": false, "IsGroup": false });
        handle(state, &tenant_id, &instance, &info, &message).await?;
    }
    Ok(())
}

async fn handle(state: &AppState, tenant_id: &str, instance: &str, info: &Value, message: &Value) -> anyhow::Result<()> {
    let tenant_id = tenant_id.to_string();

    // O modulo assistant-ia identifica lojas pelo slug (o mesmo usado nas
    // URLs do painel/vitrine), nao pelo id interno (UUID) — busca aqui em
    // vez de estender resolve_tenant_id, que outros chamadores usam so
    // pelo id.
    if let Ok(Some((slug,))) = sqlx::query_as::<_, (String,)>("SELECT slug FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .fetch_optional(&state.pool)
        .await
    {
        forward_to_assistant_ia(state, &slug, instance, info, message);
    }

    // WhatsApp has two distinct share types: a fixed pin ("locationMessage")
    // and a live/moving share ("liveLocationMessage") — both carry the same
    // lat/lng field names (mesmo formato de protocolo do WhatsApp, não muda
    // entre Baileys/whatsmeow — confirmado na doc oficial do WhatsApp).
    let location = message
        .get("locationMessage")
        .or_else(|| message.get("liveLocationMessage"));
    let Some(location) = location else {
        return Ok(());
    };
    let (Some(lat), Some(lng)) = (
        location.get("degreesLatitude").and_then(|v| v.as_f64()),
        location.get("degreesLongitude").and_then(|v| v.as_f64()),
    ) else {
        return Ok(());
    };

    // "5583999999999@s.whatsapp.net" -> "5583999999999"
    let remote_jid = info.get("Chat").and_then(|v| v.as_str()).unwrap_or("");
    let phone_digits: String = remote_jid.chars().take_while(char::is_ascii_digit).collect();
    if phone_digits.is_empty() {
        return Ok(());
    }
    let variants = phone_variants(&phone_digits);

    // No way to tell which specific order a raw WhatsApp message is "for"
    // when the same customer has more than one order awaiting a location at
    // once — so this updates all of them (within this tenant) rather than
    // guessing by recency.
    // `handle` returns anyhow::Result, and AppError isn't a std::error::Error
    // (it renders straight to an HTTP response instead) — same shape as the
    // other `?`s below that go through sqlx::Error, just needs an explicit
    // conversion since AppError doesn't implement the trait `?` relies on.
    let mut tx = tenant::tenant_tx(&state.pool, &tenant_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let result = sqlx::query(
        "UPDATE orders SET customer_lat = $1, customer_lng = $2 \
         WHERE tenant_id = $3 AND customer_whatsapp = ANY($4) AND status = 'aguardando_localizacao'",
    )
    .bind(lat)
    .bind(lng)
    .bind(&tenant_id)
    .bind(&variants)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    if result.rows_affected() > 0 {
        tracing::info!(
            "captured customer location for phone {phone_digits} ({} order(s), tenant {tenant_id})",
            result.rows_affected()
        );
    } else {
        tracing::info!("got a location from {phone_digits} but no order is awaiting one from them");
    }

    Ok(())
}

/// Brazilian mobile numbers are `55` + 2-digit DDD + either 9 digits
/// (`9XXXXXXXX`, current format) or 8 (`XXXXXXXX`, what WhatsApp sometimes
/// sends instead) — so a number stored one way often arrives the other way.
/// Returns both forms so the DB match tries either.
fn phone_variants(digits: &str) -> Vec<String> {
    let mut variants = vec![digits.to_string()];
    if digits.len() == 13 && digits.starts_with("55") {
        let (prefix, rest) = digits.split_at(4);
        if let Some(without_nine) = rest.strip_prefix('9') {
            variants.push(format!("{prefix}{without_nine}"));
        }
    } else if digits.len() == 12 && digits.starts_with("55") {
        let (prefix, rest) = digits.split_at(4);
        variants.push(format!("{prefix}9{rest}"));
    }
    variants
}

// ---------------------------------------------------------------------
// Mercado Pago — confirmação de pagamento (Pix/link/cartão da LOJA, nunca
// a conta da plataforma que cobra assinatura — essa fica em outro sistema
// inteiro, ufersin/backend).
// ---------------------------------------------------------------------

/// Valida `x-signature` (formato `ts=...,v1=...`) contra o manifest
/// `id:{data_id};request-id:{x-request-id};ts:{ts};`, HMAC-SHA256 com o
/// secret da aplicação Mercado Pago (um só pra toda a Servitrine — não é
/// por tenant). Sem secret configurado, ou assinatura ausente/malformada,
/// deixa passar (best-effort): a defesa de verdade é `fetch_payment_details`
/// logo depois, que NUNCA confia em nada do corpo — sempre rebusca o
/// pagamento na API usando o token do tenant já resolvido por outro
/// caminho (mp_user_id), então um webhook forjado não move dinheiro nenhum
/// mesmo que a assinatura passe despercebida.
fn signature_looks_valid(secret: &str, headers: &HeaderMap, data_id: &str, request_id: &str) -> bool {
    let Some(sig_header) = headers.get("x-signature").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let mut ts = None;
    let mut v1 = None;
    for part in sig_header.split(',') {
        let mut kv = part.splitn(2, '=');
        match (kv.next().map(str::trim), kv.next().map(str::trim)) {
            (Some("ts"), Some(v)) => ts = Some(v),
            (Some("v1"), Some(v)) => v1 = Some(v),
            _ => {}
        }
    }
    let (Some(ts), Some(v1)) = (ts, v1) else {
        return false;
    };
    let manifest = format!("id:{};request-id:{};ts:{};", data_id.to_lowercase(), request_id, ts);
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(manifest.as_bytes());
    let expected = hex::encode(mac.finalize().into_bytes());
    expected.eq_ignore_ascii_case(v1)
}

/// Notifica pagamento aprovado (Pix, link de pagamento ou cartão
/// tokenizado). Só campo compartilhado: `type=payment`/`data.id` aponta
/// pro pagamento na Mercado Pago; SEMPRE rebusca na API antes de gravar
/// qualquer coisa — o corpo do webhook em si nunca é fonte de verdade.
/// Sempre 200 (nunca deixa a Mercado Pago retry-storm por um evento que a
/// gente decidiu ignorar).
pub async fn mercadopago_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(payload): Json<Value>,
) -> StatusCode {
    if let Err(e) = handle_mercadopago(&state, &headers, &query, &payload).await {
        tracing::warn!("mercadopago webhook handling failed: {e:?}");
    }
    StatusCode::OK
}

async fn handle_mercadopago(
    state: &AppState,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
    payload: &Value,
) -> anyhow::Result<()> {
    let event_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if event_type != "payment" {
        return Ok(());
    }

    let payment_id = payload
        .get("data")
        .and_then(|d| d.get("id"))
        .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string())))
        .or_else(|| query.get("data.id").cloned())
        .ok_or_else(|| anyhow::anyhow!("mercadopago webhook missing data.id"))?;

    let mp_user_id = payload
        .get("user_id")
        .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string())))
        .ok_or_else(|| anyhow::anyhow!("mercadopago webhook missing user_id"))?;

    let request_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if let Some(secret) = state.mercadopago_webhook_secret.as_ref() {
        if !signature_looks_valid(secret, headers, &payment_id, &request_id) {
            tracing::warn!(
                "mercadopago webhook: assinatura ausente/invalida (payment_id={payment_id}) — \
                 seguindo mesmo assim, fetch_payment_details rebusca antes de confiar em algo"
            );
        }
    }

    let Some((tenant_id, token)) = tenant::tenant_by_mp_user_id(&state.pool, &mp_user_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
    else {
        tracing::info!("mercadopago webhook: nenhum tenant com mp_user_id={mp_user_id}, ignorando");
        return Ok(());
    };
    if token.trim().is_empty() {
        return Ok(());
    }

    let details = mercadopago_link::fetch_payment_details(state, &token, &payment_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let Some(order_id) = details.external_reference else {
        tracing::info!("mercadopago webhook: pagamento {payment_id} sem external_reference, ignorando");
        return Ok(());
    };
    if !details.status.eq_ignore_ascii_case("approved") {
        return Ok(());
    }

    let mut tx = tenant::tenant_tx(&state.pool, &tenant_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let Some(order) = orders_common::fetch_order_row(&mut *tx, &tenant_id, &order_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
    else {
        return Ok(());
    };
    // Idempotente — Pix já confirma por polling (refresh_payment) e o
    // webhook pode chegar depois (ou mais de uma vez); nunca decrementa
    // estoque/notifica duas vezes pro mesmo pedido.
    if order.payment_status == "pago" {
        return Ok(());
    }

    // Venda de balcão com cartão link/transparente nasce `status = 'pendente'`
    // (ver routes/pdv.rs::create_sale) — agora que o pagamento confirmou de
    // verdade, vira 'concluido' junto (balcão não tem pipeline de entrega,
    // então não passa por nenhum status intermediário). Pedido de
    // entrega/checkout público mantém o status como está — o pipeline dele
    // é tratado em outro lugar.
    // Link de pagamento (Checkout Pro) deixa o cliente escolher QUALQUER
    // forma na hora, mesmo a venda tendo nascido como "cartão" no PDV —
    // sincroniza `payment_method` com o que a Mercado Pago confirma ter
    // sido usado de verdade (COALESCE preserva o valor atual quando a MP
    // não devolve um método reconhecido).
    if order.delivery_type == "balcao" && order.status == "pendente" {
        sqlx::query(
            "UPDATE orders SET payment_status = 'pago', status = 'concluido', \
             payment_method = COALESCE($3, payment_method), updated_at = now()::text \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(&tenant_id)
        .bind(&order_id)
        .bind(details.payment_method)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE orders SET payment_status = 'pago', payment_method = COALESCE($3, payment_method), \
             updated_at = now()::text WHERE tenant_id = $1 AND id = $2",
        )
        .bind(&tenant_id)
        .bind(&order_id)
        .bind(details.payment_method)
        .execute(&mut *tx)
        .await?;
    }
    orders_common::decrement_stock_for_order(&mut *tx, &tenant_id, &order_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    tx.commit().await?;

    // Emissão fiscal automática (NF-e/NFC-e) -- fire-and-forget, mesmo
    // espírito do WhatsApp logo abaixo: nunca bloqueia nem falha a
    // confirmação de pagamento se a SEFAZ/Jubilados estiver fora. Só faz
    // algo se o tenant tiver `tenant_fiscal_settings.auto_emitir` ligado
    // (ver routes/fiscal.rs::maybe_auto_emit).
    {
        let pool = state.pool.clone();
        let http = state.http.clone();
        let jubilados_api_url = state.jubilados_api_url.to_string();
        let jubilados_internal_key = state.jubilados_internal_key.to_string();
        let tenant_id_bg = tenant_id.clone();
        let order_id_bg = order_id.clone();
        tokio::spawn(async move {
            crate::routes::fiscal::maybe_auto_emit(
                &pool,
                &http,
                &jubilados_api_url,
                &jubilados_internal_key,
                &tenant_id_bg,
                &order_id_bg,
            )
            .await;
        });
    }

    let tenant_row = tenant::load_tenant(&state.pool, &tenant_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let digits = whatsapp::digits_only(&order.customer_whatsapp);
    if !digits.is_empty() {
        let msg = if order.delivery_type == "balcao" {
            let total_str = format!("{:.2}", order.total).replace('.', ",");
            format!(
                "Pagamento confirmado na {}! Total: R$ {total_str}. Obrigado pela compra! 🌇",
                tenant_row.name
            )
        } else {
            let mut vtx = tenant::tenant_tx(&state.pool, &tenant_id)
                .await
                .map_err(|e| anyhow::anyhow!("{e:?}"))?;
            let mut vars = std::collections::HashMap::new();
            vars.insert("nome".to_string(), order.customer_name.clone());
            vars.insert("loja".to_string(), tenant_row.name.clone());
            let templated =
                crate::routes::eletronicos::render_whatsapp_template(&mut vtx, &tenant_id, "order_payment_confirmed", &vars)
                    .await
                    .map_err(|e| anyhow::anyhow!("{e:?}"))?;
            vtx.commit().await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
            templated.unwrap_or_else(|| {
                format!(
                    "Recebemos seu pagamento! Seu pedido #{} já está sendo preparado. 🌇",
                    orders_common::short_id(&order.id)
                )
            })
        };
        whatsapp::notify(state, &tenant_row.whatsapp_instance, &digits, &msg);
    }

    tracing::info!("mercadopago webhook: pedido {order_id} confirmado pago (payment_id={payment_id})");
    Ok(())
}

/// Faz a chamada HTTP de verdade pro módulo isolado de Assistente IA
/// (repositório separado `a-vrtek-gente`) — mesmo endpoint/payload usado
/// tanto por uma mensagem real de WhatsApp (`forward_to_assistant_ia`
/// abaixo, fire-and-forget) quanto por uma mensagem simulada disparada pelo
/// admin em `/loja/admin/chat` (`routes::admin::simulate_assistant_ia_message`,
/// chamada direta com `.await`) — extraído pra cá pra garantir que as duas
/// origens acionem EXATAMENTE o mesmo pipeline de IA, sem duplicar a lógica
/// de montagem do payload.
pub async fn send_to_assistant_ia(
    state: &AppState,
    tenant_slug: &str,
    instance: &str,
    phone: &str,
    text: Option<&str>,
    audio: Option<(&str, &str)>, // (base64, mimetype) — mensagem de voz, transcrita do lado do assistant-ia
    customer_name: Option<&str>,
    simulated: bool,
    // true = mensagem escrita pela PRÓPRIA loja (lojista respondendo na mão
    // pelo WhatsApp dele). O assistant-ia grava no histórico como
    // sender_type=humano e NÃO aciona a IA.
    from_lojista: bool,
) -> anyhow::Result<()> {
    let assistant_ia_url = std::env::var("ASSISTANT_IA_URL")
        .map_err(|_| anyhow::anyhow!("ASSISTANT_IA_URL not configured"))?;
    let (audio_base64, audio_mimetype) = match audio {
        Some((b64, mime)) => (Some(b64), Some(mime)),
        None => (None, None),
    };
    let resp = state
        .http
        .post(format!("{}/webhook/whatsapp", assistant_ia_url.trim_end_matches('/')))
        .timeout(std::time::Duration::from_secs(20))
        .json(&serde_json::json!({
            "tenant_slug": tenant_slug,
            "instance": instance,
            "phone": phone,
            "text": text,
            "audio_base64": audio_base64,
            "audio_mimetype": audio_mimetype,
            "customer_name": customer_name,
            "simulated": simulated,
            "from_lojista": from_lojista,
        }))
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("assistant-ia respondeu {status}");
    }
    Ok(())
}

fn forward_to_assistant_ia(state: &AppState, tenant_id: &str, instance: &str, info: &Value, message: &Value) {
    if std::env::var("ASSISTANT_IA_URL").is_err() {
        tracing::info!("assistant-ia forward: ASSISTANT_IA_URL not set, skipping");
        return;
    }
    let from_lojista = info.get("IsFromMe").and_then(|v| v.as_bool()).unwrap_or(false);
    // WhatsApp já manda um booleano pronto (Info.IsGroup) -- não precisa
    // mais inferir pelo sufixo do JID como no Node.
    let is_group = info.get("IsGroup").and_then(|v| v.as_bool()).unwrap_or(false);
    if is_group {
        tracing::info!("assistant-ia forward: skipping, message from a group chat");
        return;
    }
    // Localização fixa compartilhada no chat (usada pro assistente saber
    // endereço de entrega/coleta) — mesma extração de lat/lng do outro
    // handler de localização acima, só que aqui vira texto (link do Maps)
    // pra entrar na conversa como qualquer outra mensagem, sem exigir um
    // tipo de payload novo no lado do assistant-ia.
    let location_text = message
        .get("locationMessage")
        .or_else(|| message.get("liveLocationMessage"))
        .and_then(|loc| {
            let lat = loc.get("degreesLatitude").and_then(|v| v.as_f64())?;
            let lng = loc.get("degreesLongitude").and_then(|v| v.as_f64())?;
            Some(format!("[Cliente compartilhou localização fixa: https://maps.google.com/?q={lat},{lng}]"))
        });
    let text = location_text
        .as_deref()
        .or_else(|| message.get("conversation").and_then(|v| v.as_str()))
        .or_else(|| message.get("extendedTextMessage").and_then(|m| m.get("text")).and_then(|v| v.as_str()));

    // Mensagem de voz ("ptt") ou áudio comum — WhatsApp já manda o
    // conteúdo em base64 DIRETO no payload (`Message.base64`,
    // WEBHOOK_FILES=true por padrão), diferente do Node que exigia uma
    // chamada extra pra baixar. Áudio do PRÓPRIO lojista não é transcrito:
    // transcrição custa chamada de API e o ganho seria só registrar no
    // histórico o que ele mesmo falou.
    let audio_mimetype_hint = message
        .get("audioMessage")
        .and_then(|a| a.get("mimetype"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let audio = if text.is_none() && !from_lojista && message.get("audioMessage").is_some() {
        crate::whatsapp::extract_inline_media(message, audio_mimetype_hint)
    } else {
        None
    };

    if text.is_none() && audio.is_none() {
        tracing::info!("assistant-ia forward: skipping, no text/audio field in message: {message}");
        return;
    }

    let remote_jid = info.get("Chat").and_then(|v| v.as_str()).unwrap_or("");
    let phone: String = remote_jid.chars().take_while(char::is_ascii_digit).collect();
    if phone.is_empty() {
        tracing::info!("assistant-ia forward: skipping, empty phone from Chat={remote_jid}");
        return;
    }
    let customer_name = info.get("PushName").and_then(|v| v.as_str()).map(str::to_string);
    tracing::info!("assistant-ia forward: sending tenant_id={tenant_id} instance={instance} phone={phone}");

    let state = state.clone();
    let tenant_id = tenant_id.to_string();
    let instance = instance.to_string();
    let text = text.map(str::to_string);
    tokio::spawn(async move {
        // Plano Starter não tem Assistente de IA (só notificação de status
        // por WhatsApp, feature diferente) -- checa aqui, não no chamador,
        // porque é a única ponta que já roda async e tem acesso ao pool.
        match crate::features::has_feature(&state.pool, &tenant_id, crate::features::Feature::AssistenteIa).await {
            Ok(true) => {}
            Ok(false) => {
                tracing::info!("assistant-ia forward: tenant {tenant_id} sem feature assistente_ia, ignorando");
                return;
            }
            Err(e) => {
                tracing::warn!("assistant-ia forward: falha ao checar feature (ignorado, não encaminha): {e:?}");
                return;
            }
        }
        let result = send_to_assistant_ia(
            &state,
            &tenant_id,
            &instance,
            &phone,
            text.as_deref(),
            audio.as_ref().map(|(b64, mime)| (b64.as_str(), mime.as_str())),
            customer_name.as_deref(),
            false,
            from_lojista,
        )
        .await;
        match result {
            Ok(()) => tracing::info!("assistant-ia forward: sent ok"),
            Err(e) => tracing::warn!("falha ao encaminhar mensagem pro assistant-ia (ignorado): {e:?}"),
        }
    });
}

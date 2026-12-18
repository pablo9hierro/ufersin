// Teste ponta a ponta contra o ambiente local já de pé (node local/setup.mjs).
// Cria uma loja nova a cada execução; nada existente é apagado.
//   node local/tests/e2e.mjs            -> tudo
//   node local/tests/e2e.mjs --restart  -> inclui o teste de persistência (reinicia os containers)
import { execFileSync, spawn } from 'node:child_process'
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '../..')
const env = Object.fromEntries(
  fs.readFileSync(path.join(root, 'local/.env'), 'utf8').split(/\r?\n/).filter((l) => l.includes('=')).map((l) => l.split(/=(.*)/).slice(0, 2)),
)
const SB = 'http://127.0.0.1:54321'
const ENGINE = 'http://localhost:4000'
const PLATFORM = 'http://localhost:4001'
const run = Date.now().toString(36)
const ctx = {}
const results = []

async function http(url, { method, token, body, headers = {}, form, expect } = {}) {
  const res = await fetch(url, {
    method: method ?? (body !== undefined || form ? 'POST' : 'GET'),
    headers: {
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      ...headers,
    },
    body: form ?? (body !== undefined ? JSON.stringify(body) : undefined),
    signal: AbortSignal.timeout(60_000),
  })
  const text = await res.text()
  let data = text
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    /* texto puro */
  }
  if (expect !== undefined) {
    if (res.status !== expect) throw new Error(`${url}: esperado ${expect}, veio ${res.status} ${text.slice(0, 200)}`)
    return data
  }
  if (!res.ok) throw new Error(`${res.status} ${url.replace(/http:\/\/[^/]+/, '')}: ${text.slice(0, 300)}`)
  return data
}

const rpc = (fn, args, slug) =>
  http(`${SB}/rest/v1/rpc/${fn}`, {
    body: args,
    headers: { apikey: env.SUPABASE_ANON_KEY, Authorization: `Bearer ${env.SUPABASE_ANON_KEY}`, 'Content-Profile': 'servitrine', ...(slug ? { 'x-tenant-slug': slug } : {}) },
  })

function ok(cond, message) {
  if (!cond) throw new Error(message)
}

async function check(name, fn) {
  try {
    const note = await fn()
    results.push([true, name])
    console.log(`  ok   ${name}${note ? ` — ${note}` : ''}`)
  } catch (e) {
    results.push([false, name])
    console.log(`  FALHA ${name}\n        ${e.message.split('\n')[0]}`)
  }
}

/** Cria lojista -> assina -> paga (simulado) -> onboarding -> painel da loja. */
async function createStore(label, plan = 'premium') {
  const email = `${label}-${run}@e2e.servitrine.local`
  const password = 'senha-e2e-123'
  const signup = await http(`${SB}/auth/v1/signup`, { headers: { apikey: env.SUPABASE_ANON_KEY }, body: { email, password } })
  const token = signup.access_token
  ok(token, 'Auth não devolveu sessão no cadastro')
  await http(`${PLATFORM}/api/auth/bootstrap`, { token, body: { loja_nome: `Loja ${label}`, responsavel_nome: 'Teste E2E', whatsapp: '83999990001', senha: password } })
  const assinatura = await http(`${PLATFORM}/api/assinaturas`, { token, body: { plano: plan, metodo: 'pix' } })
  const slug = `${label}-${run}`
  const onboarding = {
    nome_loja: `Loja ${label}`, categoria: 'Restaurante', whatsapp: '83999990001', endereco: 'Av. Epitácio Pessoa', endereco_numero: '100',
    cor_principal: '#0f5132', slug, documento: '11144477735', tipo_documento: 'cpf', vender_externamente: true, layout_style: 'ufersin',
    pagamento_manual: true, tem_funcionarios: true, oferece_servicos: true,
  }
  return { email, password, token, assinatura, slug, onboarding }
}

async function finishStore(s) {
  const mp = await http(`${PLATFORM}/api/mercadopago/oauth/start`, { token: s.token, method: 'POST' })
  const redirect = await fetch(mp.authorize_url, { redirect: 'manual' })
  ok(redirect.headers.get('location')?.includes('status=success'), 'Mercado Pago simulado não conectou')
  const onboarding = { ...s.onboarding, forma_pagamento: 'plataforma', plataforma_pagamento: 'mercado_pago', pagamento_manual: false }
  s.onboarding = onboarding
  await http(`${PLATFORM}/api/onboarding`, { token: s.token, body: onboarding })
  const login = await http(`${ENGINE}/api/auth/admin/login`, { body: { tenant_slug: s.slug, email: s.email, password: s.password } })
  s.admin = login.token
  return s
}

const A = (p, opts = {}) => http(`${ENGINE}${p}`, { token: ctx.a.admin, ...opts })
const pub = (p, opts) => http(`${ENGINE}/api/public/catalog/${ctx.a.slug}${p}`, opts)

console.log('\nServitrine — teste ponta a ponta local\n')

await check('01 inicialização: APIs, frontends e Supabase respondem', async () => {
  for (const u of [`${ENGINE}/internal/health`, `${PLATFORM}/health`, 'http://localhost:5173/', 'http://localhost:5174/']) await http(u)
  await http(`${SB}/auth/v1/health`, { headers: { apikey: env.SUPABASE_ANON_KEY } })
})

await check('02 cadastro e autenticação do lojista (Auth local + JWT ES256)', async () => {
  ctx.a = await createStore('alfa')
  const me = await http(`${PLATFORM}/api/me`, { token: ctx.a.token })
  ok(me.email === ctx.a.email, 'perfil não confere')
  await http(`${PLATFORM}/api/me`, { expect: 401 })
})

await check('04a onboarding bloqueado antes do pagamento', async () => {
  await http(`${PLATFORM}/api/onboarding`, { token: ctx.a.token, body: ctx.a.onboarding, expect: 400 })
})

await check('13a assinatura paga em modo simulado', async () => {
  const s = await http(`${PLATFORM}/api/assinaturas/simular-pagamento`, { token: ctx.a.token, method: 'POST' })
  ok(s.status === 'ativo', `status ${s.status}`)
})

await check('03+04 onboarding cria o tenant e libera o painel', async () => {
  await finishStore(ctx.a)
  const me = await http(`${PLATFORM}/api/me`, { token: ctx.a.token })
  ok(me.onboarding_status === 'provisionado', `onboarding_status ${me.onboarding_status}`)
  ctx.b = await createStore('beta')
  await http(`${PLATFORM}/api/assinaturas/simular-pagamento`, { token: ctx.b.token, method: 'POST' })
  await finishStore(ctx.b)
})

await check('05 escolha de template (3 vitrines) sem perder dados', async () => {
  for (const layout_style of ['burgerbite', 'burgerhouse', 'ufersin', 'burgerbite']) {
    await http(`${PLATFORM}/api/onboarding`, { token: ctx.a.token, method: 'PUT', body: { ...ctx.a.onboarding, layout_style } })
    const cfg = await http(`${PLATFORM}/api/public/tenant-config/${ctx.a.slug}`)
    ok(cfg.layout_style === layout_style, `esperado ${layout_style}, veio ${cfg.layout_style}`)
  }
})

await check('07 cadastro manual de categoria e produtos', async () => {
  const cat = await A('/api/admin/categories', { body: { name: 'Lanches' } })
  ctx.burger = await A('/api/admin/products', { body: { name: 'X-Burger E2E', description: 'teste', price: 25, quantity: 20, category_id: cat.id, low_stock_threshold: 3 } })
  ctx.suco = await A('/api/admin/products', { body: { name: 'Suco E2E', price: 8, quantity: 2, category_id: cat.id, low_stock_threshold: 5 } })
  const list = await pub('/products')
  ok(list.length === 2, `vitrine mostra ${list.length}`)
})

await check('07b upload de imagem no storage local', async () => {
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhWpelQAAAABJRU5ErkJggg==', 'base64')
  const form = new FormData()
  form.append('file', new Blob([png], { type: 'image/png' }), 'p.png')
  const { url } = await A('/api/admin/products/upload-image', { form })
  ok(url.startsWith('http://localhost:54321/'), url)
  const img = await fetch(url)
  ok(img.ok, `imagem pública ${img.status}`)
})

await check('08 importação CSV com validação, duplicidade e relatório', async () => {
  const form = new FormData()
  form.append('file', new Blob(['nome;preco;quantidade;categoria;codigo_barras\nBatata E2E;12,50;30;Lanches;789000111\nX-Burger E2E;99,00;1;;\n;5,00;1;;\n'], { type: 'text/csv' }), 'lista.csv')
  const p = await A('/api/admin/imports/preview', { form })
  ok(p.mapping.name === 0 && p.mapping.price === 1, 'mapeamento automático')
  const rows = p.rows.map((r) => Object.fromEntries(Object.entries(p.mapping).map(([f, i]) => [f, r[i] ?? ''])))
  const body = { rows, on_duplicate: 'ignorar', filename: p.filename, source: p.source }
  const dry = await A('/api/admin/imports/commit', { body: { ...body, dry_run: true } })
  ok((await pub('/products')).length === 2, 'dry run gravou')
  const done = await A('/api/admin/imports/commit', { body })
  ok(dry.created === 1 && done.created === 1 && done.skipped === 1 && done.errors === 1, JSON.stringify([done.created, done.skipped, done.errors]))
})

await check('08b importação XML de fornecedor', async () => {
  const form = new FormData()
  form.append('file', new Blob(['<nfeProc><det><prod><cProd>1</cProd><cEAN>7890001112223</cEAN><xProd>Refri XML E2E</xProd><qCom>12.0000</qCom><vUnCom>3.50</vUnCom></prod></det></nfeProc>']), 'nota.xml')
  const p = await A('/api/admin/imports/preview', { form })
  ok(p.rows.length === 1 && p.source === 'xml', 'itens do XML')
})

await check('08c cadastro por IA (adaptador simulado, identificado)', async () => {
  const form = new FormData()
  form.append('file', new Blob([Buffer.from([255, 216, 255, 224])], { type: 'image/jpeg' }), 'suco-de-uva.jpg')
  const out = await A('/api/admin/ai/product-suggestion', { form })
  ok(out.simulated === true && out.suggestion.category === 'Bebidas', JSON.stringify(out.suggestion))
})

await check('09 cadastro de serviço aparece na vitrine', async () => {
  await A('/api/admin/services', { body: { name: 'Montagem E2E', description: 'x', price: 40, category_id: null } })
  const s = await pub('/services')
  ok(s.some((x) => x.name === 'Montagem E2E'), 'serviço não listado')
})

await check('10 estoque: ajuste, histórico e alerta de mínimo', async () => {
  await A('/api/admin/stock/adjust', { body: { product_id: ctx.burger.id, new_quantity: 25, reason: 'contagem' } })
  const mov = await A(`/api/admin/stock/movements?product_id=${ctx.burger.id}`)
  ok(mov.some((m) => m.reason === 'ajuste: contagem' && m.delta === 5), 'movimento não registrado')
  const rep = await A('/api/admin/stock/report')
  ok(rep.products.find((p) => p.id === ctx.suco.id).low === true, 'alerta de baixo estoque')
})

await check('12 cupom criado pelo lojista e validado na vitrine', async () => {
  await rpc('admin_create_coupon', { p_token: ctx.a.admin, p_code: 'E2E10', p_discount_type: 'percent', p_discount_value: 10, p_shipping_discount_type: null, p_shipping_discount_value: null, p_allow_promotion_checkout: true, p_combinable_with_public: true, p_starts_at: null, p_expires_at: null, p_max_uses: null, p_product_discounts: [], p_message_template: null, p_bday_customer_days_before: null, p_bday_store_date: null, p_bday_store_days_before: null, p_description: 'teste' })
  const v = await rpc('validate_coupon', { p_code: 'E2E10', p_promotion_id: null, p_customer_birthdate: null, p_customer_whatsapp: null }, ctx.a.slug)
  ok(v.code === 'E2E10', JSON.stringify(v))
})

await check('11+12+14 compra do cliente na vitrine com cupom', async () => {
  const order = await rpc('create_order', {
    p_customer_name: 'Cliente E2E', p_customer_whatsapp: '5583988887777', p_delivery_type: 'retirada', p_payment_method: 'pix',
    p_neighborhood: null, p_address: null, p_items: [{ product_id: ctx.burger.id, quantity: 2 }], p_customer_lat: null, p_customer_lng: null,
    p_reference_point: null, p_customer_birthdate: null, p_coupon_code: 'E2E10', p_promotion_id: null, p_tenant_slug: ctx.a.slug,
    p_emitir_nota_fiscal: false, p_destinatario_documento_tipo: null, p_destinatario_documento: null, p_destinatario_nome: null,
    p_destinatario_uf: null, p_destinatario_municipio_ibge: null, p_destinatario_cep: null, p_destinatario_endereco: null, p_contribuinte_icms: false,
  }, ctx.a.slug)
  ctx.order = order
  ok(order.id, 'sem id')
  ok(Math.abs(order.total - 45) < 0.01, `total com 10% deveria ser 45, veio ${order.total}`)
  const tracked = await rpc('track_orders_by_phone', { p_whatsapp: '5583988887777' }, ctx.a.slug)
  ok(tracked.some((o) => o.id === order.id), 'cliente não encontra o pedido')
  return `total ${order.total}`
})

await check('13+25 pagamento simulado: recusa, aprovação, baixa de estoque e estorno', async () => {
  const mk = () => A('/api/admin/payments', { body: { provider: 'pagseguro', method: 'pix', order_id: ctx.order.id } }).then((l) => l[0])
  const declined = await mk()
  await A(`/api/admin/payments/${declined.id}/simular`, { body: { outcome: 'recusado' } })
  const tx = await mk()
  ok(tx.pix_copia_cola.startsWith('PIX-SIMULADO'), 'pix simulado identificado')
  const before = (await A(`/api/admin/products/${ctx.burger.id}`)).quantity
  await A(`/api/admin/payments/${tx.id}/simular`, { body: { outcome: 'aprovado' } })
  await A(`/api/admin/payments/${tx.id}/simular`, { body: { outcome: 'aprovado' } })
  const after = (await A(`/api/admin/products/${ctx.burger.id}`)).quantity
  ok(before - after === 2, `estoque ${before} -> ${after}`)
  for (const provider of ['stripe', 'mercadopago']) {
    const t = (await A('/api/admin/payments', { body: { provider, method: 'link', amount: 10 } }))[0]
    await A(`/api/admin/payments/${t.id}/simular`, { body: { outcome: 'aprovado' } })
    const l = await A(`/api/admin/payments/${t.id}/estornar`, { body: {} })
    ok(l.find((x) => x.id === t.id).status === 'estornado', 'estorno')
  }
})

await check('13b Pix da vitrine com Mercado Pago simulado: QR, confirmação e baixa', async () => {
  const o = await newOrder('retirada')
  await A(`/api/admin/orders/${o.id}/status`, { method: 'PATCH', body: { status: 'montando_pedido' } }).catch(() => {})
  const pix = await rpc('create_order', { p_customer_name: 'Pix E2E', p_customer_whatsapp: '5583944443333', p_delivery_type: 'retirada', p_payment_method: 'pix', p_neighborhood: null, p_address: null, p_items: [{ product_id: ctx.burger.id, quantity: 1 }], p_customer_lat: null, p_customer_lng: null, p_reference_point: null, p_customer_birthdate: null, p_coupon_code: null, p_promotion_id: null, p_tenant_slug: ctx.a.slug, p_emitir_nota_fiscal: false, p_destinatario_documento_tipo: null, p_destinatario_documento: null, p_destinatario_nome: null, p_destinatario_uf: null, p_destinatario_municipio_ibge: null, p_destinatario_cep: null, p_destinatario_endereco: null, p_contribuinte_icms: false }, ctx.a.slug)
  const charged = await http(`${ENGINE}/api/orders/${pix.id}/create-pix-payment`, { method: 'POST' })
  ok(charged.pix_copia_cola?.startsWith('PIX-SIMULADO') && charged.pix_qr_base64?.length > 100, 'sem QR simulado')
  const before = (await A(`/api/admin/products/${ctx.burger.id}`)).quantity
  const paid = await http(`${ENGINE}/api/orders/${pix.id}/simulate-pix-paid`, { method: 'POST' })
  ok(paid.payment_status === 'pago', paid.payment_status)
  ok(before - (await A(`/api/admin/products/${ctx.burger.id}`)).quantity === 1, 'estoque não baixou')
})

await check('15 kanban: pedido avança pelos estados', async () => {
  for (const status of ['montando_pedido', 'pedido_pronto', 'retiradas', 'concluido']) {
    const o = await A(`/api/admin/orders/${ctx.order.id}/status`, { method: 'PATCH', body: { status } })
    ok(o.status === status, o.status)
  }
  await A(`/api/admin/orders/${ctx.order.id}/status`, { method: 'PATCH', body: { status: 'pendente' }, expect: 400 })
})

let storeLocated = false
async function newOrder(deliveryType, qty = 1) {
  if (deliveryType === 'entrega' && !storeLocated) {
    // o lojista define a localizacao exata da loja antes de entregar
    await A('/api/admin/shipping-settings', { method: 'PUT', body: { price_per_km: 1.5, store_lat: -7.1195, store_lng: -34.845, max_km: 30 } })
    storeLocated = true
  }
  return rpc('create_order', {
    p_customer_name: 'Cliente Entrega', p_customer_whatsapp: '5583977776666', p_delivery_type: deliveryType, p_payment_method: 'dinheiro',
    p_neighborhood: 'Centro', p_address: 'Rua A, 10', p_items: [{ product_id: ctx.burger.id, quantity: qty }], p_customer_lat: -7.12, p_customer_lng: -34.86,
    p_reference_point: null, p_customer_birthdate: null, p_coupon_code: null, p_promotion_id: null, p_tenant_slug: ctx.a.slug,
    p_emitir_nota_fiscal: false, p_destinatario_documento_tipo: null, p_destinatario_documento: null, p_destinatario_nome: null,
    p_destinatario_uf: null, p_destinatario_municipio_ibge: null, p_destinatario_cep: null, p_destinatario_endereco: null, p_contribuinte_icms: false,
  }, ctx.a.slug)
}

await check('16 cozinha: conta própria vê e prepara pedidos', async () => {
  await A('/api/admin/cozinha-users', { body: { name: 'Chef', phone: '83911112222', password: 'cozinha123' } })
  const k = await http(`${ENGINE}/api/auth/cozinha/login`, { body: { tenant_slug: ctx.a.slug, phone: '83911112222', password: 'cozinha123' } })
  const o = await newOrder('retirada')
  const list = await http(`${ENGINE}/api/admin/orders`, { token: k.token })
  ok(list.some((x) => x.id === o.id), 'pedido não aparece na cozinha')
  await http(`${ENGINE}/api/admin/orders/${o.id}/status`, { token: k.token, method: 'PATCH', body: { status: 'montando_pedido' } })
  await http(`${ENGINE}/api/admin/products`, { token: k.token, expect: 403 })
})

await check('17 vendedor: login, catálogo e venda no PDV', async () => {
  await A('/api/admin/vendedores', { body: { name: 'Vendedora', phone: '83922223333', password: 'vende123', commission_active: true, commission_percent: 5 } })
  const v = await http(`${ENGINE}/api/auth/vendedor/login`, { body: { tenant_slug: ctx.a.slug, phone: '83922223333', password: 'vende123' } })
  const products = await http(`${ENGINE}/api/pdv/products`, { token: v.token })
  ok(products.length >= 3, 'catálogo do PDV')
  await http(`${ENGINE}/api/pdv/sales`, { token: v.token, body: { items: [{ product_id: ctx.burger.id, quantity: 1 }], payment_method: 'dinheiro', customer_name: 'Balcão', customer_whatsapp: '83955554444' } })
  const rel = await http(`${ENGINE}/api/pdv/relatorio`, { token: v.token })
  ok(JSON.stringify(rel).length > 2, 'relatório do vendedor')
})

await check('18+19 motoboy: corrida, posição, rastreio e entrega', async () => {
  await A('/api/admin/motoboys', { body: { name: 'Moto', phone: '83933334444', password: 'moto123' } })
  const m = await http(`${ENGINE}/api/auth/motoboy/login`, { body: { tenant_slug: ctx.a.slug, phone: '83933334444', password: 'moto123' } })
  const o = await newOrder('entrega')
  for (const status of ['montando_pedido', 'pedido_pronto']) await A(`/api/admin/orders/${o.id}/status`, { method: 'PATCH', body: { status } })
  await http(`${ENGINE}/api/motoboy/runs/start`, { token: m.token, body: { order_ids: [o.id] } })
  const active = await rpc('motoboy_active_run', { p_token: m.token }, ctx.a.slug)
  ok(JSON.stringify(active).includes(o.id), 'corrida ativa')
  await rpc('motoboy_update_run_position', { p_token: m.token, p_lat: -7.121, p_lng: -34.861, p_heading: 90 }, ctx.a.slug)
  const pos = await rpc('track_delivery_position', { p_order_id: o.id }, ctx.a.slug)
  ok(pos && JSON.stringify(pos).includes('-7.12'), `rastreio: ${JSON.stringify(pos)}`)
  const done = await rpc('motoboy_complete_current_delivery', { p_token: m.token, p_payment_confirmed: true }, ctx.a.slug)
  const after = (await A('/api/admin/orders')).find((x) => x.id === o.id)
  ok(['entregue', 'concluido'].includes(after.status) && after.payment_status === 'pago', `pedido ficou ${after.status}/${after.payment_status} ${JSON.stringify(done)}`)
})

await check('20 CRM: indicadores, consentimento (LGPD) e campanha', async () => {
  let ins = await A('/api/admin/crm/insights')
  ok(ins.summary.customers >= 2, `clientes ${ins.summary.customers}`)
  const first = await A('/api/admin/crm/campaigns', { body: { name: 'Sem consentimento', kind: 'fidelizacao', audience: 'todos', message: 'Oi {nome}' } })
  ok(first[0].sent === 0 && first[0].skipped_no_consent > 0, 'enviou sem consentimento')
  await A('/api/admin/crm/consent', { method: 'PUT', body: { whatsapp: '5583988887777', opt_in: true } })
  const second = await A('/api/admin/crm/campaigns', { body: { name: 'Com consentimento', kind: 'recuperacao', audience: 'todos', message: 'Oi {nome}' } })
  ok(second[0].sent === 1, `enviadas ${second[0].sent}`)
  const legacy = await rpc('admin_crm_customers', { p_token: ctx.a.admin }, ctx.a.slug)
  ok(Array.isArray(legacy) && legacy.length >= 1, 'tela de CRM existente vazia')
})

await check('21 Super Admin: configura integrações e controla por loja', async () => {
  const login = await http(`${SB}/auth/v1/token?grant_type=password`, { headers: { apikey: env.SUPABASE_ANON_KEY }, body: { email: 'superadmin@servitrine.local', password: 'servitrine123' } })
  ctx.super = login.access_token
  await http(`${PLATFORM}/api/superadmin/integrations`, { token: ctx.a.token, expect: 403 })
  const d = await http(`${PLATFORM}/api/superadmin/integrations`, { token: ctx.super })
  ok(d.integrations.length === 8, `integrações ${d.integrations.length}`)
  await http(`${PLATFORM}/api/superadmin/integrations/99food`, { token: ctx.super, method: 'PUT', body: { enabled: true, mode: 'simulado', config: {}, secrets: { app_secret: 'segredo-e2e' } } })
  const after = await http(`${PLATFORM}/api/superadmin/integrations`, { token: ctx.super })
  ok(!JSON.stringify(after).includes('segredo-e2e'), 'segredo devolvido ao navegador')
  const t = await http(`${PLATFORM}/api/superadmin/integrations/stripe/test`, { token: ctx.super, method: 'POST' })
  ok(t.ok && t.mode === 'simulado', t.message)
  const tenant = d.tenants.find((x) => x.slug === ctx.b.slug)
  await http(`${PLATFORM}/api/superadmin/integrations/melhorenvio/tenants/${tenant.id}`, { token: ctx.super, method: 'PUT', body: { enabled: false } })
  await http(`${ENGINE}/api/admin/shipping/quote`, { token: ctx.b.admin, body: { to_postal_code: '01001000', package: { width_cm: 10, height_cm: 10, length_cm: 10, weight_kg: 1 } }, expect: 403 })
  const overview = await http(`${PLATFORM}/api/superadmin/overview`, { token: ctx.super })
  ok(overview.lojas_total >= 2, 'visão geral')
})

await check('22 99Entrega (simulado): cotação, corrida, entregador e entrega', async () => {
  await A('/api/admin/delivery/settings', { method: 'PUT', body: { mode: 'manual', primary_provider: '99entrega', fallback_provider: null, max_auto_diff: null } })
  const o = await newOrder('entrega')
  const q = await A(`/api/admin/orders/${o.id}/delivery/quote`, { method: 'POST' })
  ok(q[0].provider === '99entrega' && q[0].amount > 0, JSON.stringify(q))
  await A(`/api/admin/orders/${o.id}/delivery/dispatch`, { method: 'POST' })
  await A(`/api/admin/orders/${o.id}/delivery/dispatch`, { method: 'POST', expect: 409 })
  let last
  for (let i = 0; i < 5; i++) last = await A(`/api/admin/orders/${o.id}/delivery/simulate-advance`, { method: 'POST' })
  ok(last.status === 'delivered' && last.courier.simulado, last.status)
  const o2 = await newOrder('entrega')
  await A(`/api/admin/orders/${o2.id}/delivery/dispatch`, { method: 'POST' })
  await A(`/api/admin/orders/${o2.id}/delivery/cancel`, { method: 'POST' })
})

await check('23 99Food: pedido simulado, webhook assinado e ciclo no Kanban', async () => {
  const sim = await A('/api/admin/99food/simulate', { method: 'POST' })
  const orders = await A('/api/admin/orders')
  ok(orders.some((o) => o.id === sim.order_id && o.payment_status === 'pago'), 'pedido não entrou no Kanban')
  await A(`/api/admin/orders/${sim.order_id}/status`, { method: 'PATCH', body: { status: 'montando_pedido' } })
  await new Promise((r) => setTimeout(r, 800))
  const f = await A('/api/admin/99food/orders')
  ok(f.find((x) => x.order_id === sim.order_id).status === 'confirmado', 'Kanban não confirmou na 99Food')
  const body = JSON.stringify({ app_id: 1, app_shop_id: ctx.a.slug, type: 'orderNew', data: { order_id: Number(Date.now()), order_info: { price: { real_pay_price: 2500 }, receive_address: { name: 'Via Webhook', phone: '83900001111' }, order_items: [{ app_item_id: ctx.burger.id, name: 'X-Burger E2E', amount: 1, sku_price: 2500, total_price: 2500 }] } } })
  const sign = crypto.createHash('md5').update(body + 'segredo-e2e').digest('hex')
  const send = (h) => fetch(`${ENGINE}/api/webhooks/99food`, { method: 'POST', headers: { 'Content-Type': 'application/json', 'didi-header-sign': h }, body })
  ok((await send('errado')).status === 401, 'assinatura errada aceita')
  const r1 = await (await send(sign)).json()
  await send(sign)
  ok(r1.errno === 0, r1.errmsg)
  const again = await A('/api/admin/99food/orders')
  ok(again.length === f.length + 1, 'webhook repetido duplicou')
})

await check('24 Melhor Envio (simulado): cotação, compra, etiqueta e rastreio', async () => {
  await A('/api/admin/integrations/melhorenvio', { method: 'PUT', body: { enabled: true, config: { from_postal_code: '58000000' }, secrets: {} } })
  const pkg = { width_cm: 20, height_cm: 10, length_cm: 30, weight_kg: 1 }
  const q = await A('/api/admin/shipping/quote', { body: { to_postal_code: '01001-000', package: pkg } })
  ok(q.services.length === 4, 'serviços')
  const list = await A('/api/admin/shipping/shipments', { body: { service_id: '1', to_postal_code: '01001000', package: pkg, recipient: { name: 'Destino' } } })
  const id = list[0].id
  const bought = await A(`/api/admin/shipping/shipments/${id}/comprar`, { method: 'POST' })
  const s = bought.find((x) => x.id === id)
  ok(s.status === 'etiqueta_gerada' && s.tracking_code, s.status)
  const label = await (await fetch(s.label_url)).text()
  ok(label.includes('SEM VALOR POSTAL'), 'etiqueta')
  for (let i = 0; i < 3; i++) await A(`/api/admin/shipping/shipments/${id}/rastrear`, { method: 'POST' })
  ok((await A('/api/admin/shipping/shipments')).find((x) => x.id === id).status === 'entregue', 'rastreio')
  const pq = await pub('/shipping-quote', { body: { to_postal_code: '50000000' } })
  ok(pq.services.length === 4, 'cotação pública')
})

await check('26 WhatsApp oficial (simulado): envio, webhook e localização do cliente', async () => {
  const st = await A('/api/admin/whatsapp/status')
  ok(st.instance.state === 'open' && st.mode === 'simulado', JSON.stringify(st))
  await A('/api/admin/whatsapp/test', { body: { phone: '5583988887777', message: 'teste e2e' } })
  const o = await newOrder('entrega')
  const payload = { entry: [{ changes: [{ value: { metadata: { phone_number_id: `loja-${ctx.a.slug}` }, contacts: [{ profile: { name: 'C' } }], messages: [{ id: 'wamid.1', from: '5583977776666', type: 'location', location: { latitude: -7.2, longitude: -34.9 } }] } }] }] }
  await http(`${ENGINE}/api/webhooks/whatsapp`, { body: payload, headers: {} }).catch((e) => { if (!/200/.test(e.message)) throw e })
  const msgs = await A('/api/admin/whatsapp/messages')
  ok(msgs.some((m) => m.direction === 'in') && msgs.some((m) => m.body === 'teste e2e' && m.status === 'simulada'), 'mensagens não registradas')
  return `pedido ${o.id.slice(0, 8)}`
})

await check('27 MCP: ferramentas reais, escopos, confirmação, auditoria e revogação', async () => {
  const { token } = await A('/api/admin/mcp/tokens', { body: { name: 'e2e', authorized_person: 'Dono', scopes: ['loja:ler', 'pedidos:ler', 'produtos:ler', 'estoque:ler', 'estoque:escrever'], expires_in_days: 1 } })
  const call = async (method, params, t = token) => http(`${ENGINE}/mcp`, { token: t, body: { jsonrpc: '2.0', id: 1, method, params } })
  const init = await call('initialize', { protocolVersion: '2025-06-18' })
  ok(init.result.serverInfo.name === 'servitrine', 'initialize')
  const tools = (await call('tools/list')).result.tools.map((t) => t.name)
  ok(tools.includes('listar_pedidos') && !tools.includes('criar_produto'), tools.join(','))
  const text = async (name, args) => JSON.parse((await call('tools/call', { name, arguments: args })).result.content[0].text)
  const orders = await text('listar_pedidos', {})
  ok(orders.length > 0 && orders[0].customer_whatsapp.endsWith('****'), 'telefone sem máscara')
  const denied = (await call('tools/call', { name: 'resumo_vendas', arguments: {} })).result
  ok(denied.isError, 'escopo não bloqueou')
  const pending = await text('ajustar_estoque', { produto_id: ctx.suco.id, nova_quantidade: 40, motivo: 'reposição' })
  ok(pending.confirmacao_necessaria && (await A(`/api/admin/products/${ctx.suco.id}`)).quantity !== 40, 'alterou sem confirmar')
  await text('confirmar_operacao', { confirmacao_id: pending.confirmacao_id })
  ok((await A(`/api/admin/products/${ctx.suco.id}`)).quantity === 40, 'confirmação não executou')
  ok((await call('tools/call', { name: 'confirmar_operacao', arguments: { confirmacao_id: pending.confirmacao_id } })).result.isError, 'confirmação reutilizada')
  // ponte stdio
  const child = spawn('node', [path.join(root, 'mcp/stdio.mjs')], { env: { ...process.env, SERVITRINE_MCP_TOKEN: token } })
  const line = await new Promise((resolve, reject) => {
    let buf = ''
    child.stdout.on('data', (d) => { buf += d; if (buf.includes('\n')) resolve(buf.split('\n')[0]) })
    child.on('error', reject)
    setTimeout(() => reject(new Error('stdio sem resposta')), 15000)
    child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: 7, method: 'tools/call', params: { name: 'resumo_loja', arguments: {} } }) + '\n')
  })
  child.kill()
  ok(JSON.parse(line).result.content[0].text.includes(ctx.a.slug), 'stdio')
  const audit = await A('/api/admin/mcp/audit')
  ok(audit.length >= 4, 'auditoria')
  const t = await A('/api/admin/mcp/tokens')
  await A(`/api/admin/mcp/tokens/${t.tokens[0].id}`, { method: 'DELETE' })
  await http(`${ENGINE}/mcp`, { token, body: { jsonrpc: '2.0', id: 1, method: 'ping' }, expect: 401 })
})

await check('28 isolamento entre lojas (API, banco/RPC e vitrine)', async () => {
  const B = (p, o = {}) => http(`${ENGINE}${p}`, { token: ctx.b.admin, ...o })
  ok((await B('/api/admin/products')).length === 0, 'loja B vê produtos de A')
  ok((await B('/api/admin/orders')).length === 0, 'loja B vê pedidos de A')
  await B(`/api/admin/products/${ctx.burger.id}`, { expect: 404 })
  await B(`/api/admin/orders/${ctx.order.id}/status`, { method: 'PATCH', body: { status: 'montando_pedido' }, expect: 404 })
  await B('/api/admin/stock/adjust', { body: { product_id: ctx.burger.id, new_quantity: 0, reason: 'x' }, expect: 404 })
  ok((await rpc('admin_list_coupons', { p_token: ctx.b.admin }, ctx.a.slug)).length === 0, 'loja B vê cupons de A mesmo forjando o cabeçalho')
  ok((await rpc('admin_crm_customers', { p_token: ctx.b.admin }, ctx.a.slug)).length === 0, 'loja B vê clientes de A')
  const v = await rpc('validate_coupon', { p_code: 'E2E10', p_promotion_id: null, p_customer_birthdate: null, p_customer_whatsapp: null }, ctx.b.slug).then(() => 'aceito', () => 'recusado')
  ok(v === 'recusado', 'cupom de A vale na loja B')
  const direct = await fetch(`${SB}/rest/v1/products?select=*`, { headers: { apikey: env.SUPABASE_ANON_KEY, 'Accept-Profile': 'servitrine' } })
  ok(!direct.ok || (await direct.json()).length === 0, 'anon lê produtos direto no banco')
})

await check('15b login do cliente por conta (cadastro, entrar, histórico) por loja', async () => {
  const phone = '5583966665555'
  const reg = await rpc('customer_register', { p_whatsapp: phone, p_password: '123456', p_name: 'Conta E2E', p_email: 'c@e2e.local', p_birthdate: '1990-01-01', p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  ok(reg.token, JSON.stringify(reg))
  const login = await rpc('customer_login', { p_whatsapp: phone, p_password: '123456', p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  ok(login.token, 'login')
  const me = await rpc('customer_me', { p_token: login.token }, ctx.a.slug)
  ok(me.name === 'Conta E2E', JSON.stringify(me))
  await rpc('customer_toggle_favorite', { p_token: login.token, p_product_id: ctx.burger.id }, ctx.a.slug)
  const fav = await rpc('customer_list_favorites', { p_token: login.token }, ctx.a.slug)
  ok(fav.length === 1, 'favoritos')
  await rpc('customer_list_orders', { p_token: login.token }, ctx.a.slug)
  const other = await rpc('customer_login', { p_whatsapp: phone, p_password: '123456', p_tenant_slug: ctx.b.slug }, ctx.b.slug).then(() => 'entrou', () => 'recusado')
  ok(other === 'recusado', 'conta da loja A entra na B')
})

await check('15c OTP: código por WhatsApp (simulado) autentica o cliente', async () => {
  const phone = '5583955550000'
  await http(`${ENGINE}/api/customer/request-login-code`, { body: { whatsapp: phone, name: 'OTP E2E', tenant: ctx.a.slug } })
  await new Promise((r) => setTimeout(r, 500))
  const msg = (await A('/api/admin/whatsapp/messages')).find((m) => m.phone.endsWith('955550000'))
  const code = msg?.body.match(/\b\d{4}\b/)?.[0]
  ok(code, 'código de 4 dígitos não chegou no simulador')
  const out = await rpc('customer_verify_login_code', { p_whatsapp: phone, p_code: code, p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  ok(out.token, JSON.stringify(out))
  // força bruta: depois de 5 erros o número é bloqueado
  const attempts = []
  for (let i = 0; i < 7; i++) {
    attempts.push(await rpc('customer_verify_login_code', { p_whatsapp: '5583944440000', p_code: '0000', p_tenant_slug: ctx.a.slug }, ctx.a.slug).then(() => 'aceito', (e) => e.message))
  }
  ok(!attempts.includes('aceito') && attempts.at(-1).includes('muitas tentativas'), attempts.at(-1))
  // recuperação de senha: código de 3 dígitos e senha nova de 6
  const account = '5583966665555'
  await http(`${ENGINE}/api/customer/request-password-reset`, { body: { whatsapp: account, tenant: ctx.a.slug } })
  await new Promise((r) => setTimeout(r, 500))
  const reset = (await A('/api/admin/whatsapp/messages')).find((m) => m.phone.endsWith('966665555') && /\b\d{3}\b/.test(m.body))?.body.match(/\b\d{3}\b/)?.[0]
  ok(reset, 'código de recuperação não chegou')
  await rpc('customer_verify_reset_code', { p_whatsapp: account, p_code: reset, p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  await rpc('customer_reset_password', { p_whatsapp: account, p_code: reset, p_new_password: '654321', p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  ok((await rpc('customer_login', { p_whatsapp: account, p_password: '654321', p_tenant_slug: ctx.a.slug }, ctx.a.slug)).token, 'senha nova não entra')
})

await check('06 CMS: aparência da vitrine por loja', async () => {
  await rpc('admin_update_carousel_style', { p_token: ctx.a.admin, p_style: 'atual' }, ctx.a.slug)
  await rpc('admin_update_hero_image', { p_token: ctx.a.admin, p_image_url: 'http://localhost:54321/hero-a.png' }, ctx.a.slug)
  const read = async (slug) => (await fetch(`${SB}/rest/v1/site_settings?select=hero_image_url`, { headers: { apikey: env.SUPABASE_ANON_KEY, 'Accept-Profile': 'servitrine', 'x-tenant-slug': slug } })).json()
  ok((await read(ctx.a.slug))[0]?.hero_image_url.endsWith('hero-a.png'), 'não salvou')
  ok(!JSON.stringify(await read(ctx.b.slug)).includes('hero-a'), 'aparência vazou para outra loja')
})

await check('banco: todas as leituras RPC do painel, motoboy e cliente executam', async () => {
  const admin = ['admin_crm_customers', 'admin_financeiro', 'admin_list_categories', 'admin_list_coupons', 'admin_list_motoboys', 'admin_list_orders', 'admin_list_products', 'admin_list_promotions', 'admin_list_segments', 'admin_list_vendedores']
  const failures = []
  const tryRpc = (fn, args) => rpc(fn, args, ctx.a.slug).catch((e) => failures.push(`${fn}: ${e.message.slice(-140)}`))
  for (const fn of admin) await tryRpc(fn, { p_token: ctx.a.admin })
  await tryRpc('admin_financeiro_timeseries', { p_token: ctx.a.admin, p_days: 30 })
  const m = await http(`${ENGINE}/api/auth/motoboy/login`, { body: { tenant_slug: ctx.a.slug, phone: '83933334444', password: 'moto123' } })
  for (const fn of ['motoboy_active_run', 'motoboy_financeiro', 'motoboy_order_counts']) await tryRpc(fn, { p_token: m.token })
  await tryRpc('motoboy_list_orders', { p_token: m.token, p_status: null })
  const v = await http(`${ENGINE}/api/auth/vendedor/login`, { body: { tenant_slug: ctx.a.slug, phone: '83922223333', password: 'vende123' } })
  await tryRpc('vendedor_relatorio', { p_token: v.token })
  const c = await rpc('customer_login', { p_whatsapp: '5583966665555', p_password: '654321', p_tenant_slug: ctx.a.slug }, ctx.a.slug)
  for (const fn of ['customer_list_coupons', 'customer_list_favorites', 'customer_list_orders']) await tryRpc(fn, { p_token: c.token })
  for (const fn of ['list_active_promotions', 'list_promotional_products', 'product_sales_counts']) await tryRpc(fn, {})
  const pub = await rpc('get_public_tenant_config', { p_slug: ctx.a.slug }, ctx.a.slug)
  if (pub?.slug !== ctx.a.slug) failures.push('get_public_tenant_config sem dados')
  ok(failures.length === 0, failures.join(' | '))
})

await check('29 impressão: comanda de cozinha e comprovante sem impressora física', async () => {
  await A('/api/admin/printers', { body: { name: 'Cozinha', sector: 'cozinha', kind: 'local', columns: 32 } })
  const k = await A('/api/admin/print', { body: { order_id: ctx.order.id, doc_type: 'cozinha' } })
  const c = await A('/api/admin/print', { body: { order_id: ctx.order.id, doc_type: 'comprovante' } })
  ok(k.status === 'visualizacao' && k.content.includes('COZINHA') && !k.content.includes('R$') && c.content.includes('TOTAL') && c.escpos_base64.length > 20, k.content)
  await A('/api/admin/printers', { body: { name: 'x', sector: 'geral', kind: 'rede', address: '169.254.169.254' }, expect: 400 })
})

await check('19b vitrine pública por slug e demo seedada', async () => {
  const demo = await http(`${ENGINE}/api/public/catalog/servitrine-demo/products`)
  ok(demo.length > 0, 'demo sem produtos')
  const vit = await http(`${ENGINE}/api/public/tenant-vertical/demo-eletronica`)
  ok(JSON.stringify(vit).includes('eletronicos'), 'demo de assistência técnica não seedada')
})

await check('09b assistência técnica: solicitação pública na vitrine', async () => {
  const cat = await http(`${ENGINE}/api/public/eletronicos/demo-eletronica/catalog`)
  ok(JSON.stringify(cat).length > 100, 'catálogo técnico')
})

if (process.argv.includes('--restart')) {
  await check('30 persistência após reiniciar os serviços', async () => {
    execFileSync('docker', ['compose', '--env-file', path.join(root, 'local/.env'), '-f', path.join(root, 'local/docker-compose.yml'), 'restart'], { stdio: 'ignore' })
    for (let i = 0; i < 60; i++) {
      if (await fetch(`${ENGINE}/internal/health`).then((r) => r.ok, () => false)) break
      await new Promise((r) => setTimeout(r, 2000))
    }
    const products = await A('/api/admin/products')
    const orders = await A('/api/admin/orders')
    ok(products.length >= 3 && orders.some((o) => o.id === ctx.order.id), 'dados perdidos')
    return `${products.length} produtos, ${orders.length} pedidos`
  })
}

const failed = results.filter((r) => !r[0])
console.log(`\n${results.length - failed.length}/${results.length} verificações passaram`)
if (ctx.a) console.log(`Loja criada no teste: http://localhost:5173/?tenant=${ctx.a.slug}  (${ctx.a.email} / ${ctx.a.password})`)
process.exit(failed.length ? 1 : 0)

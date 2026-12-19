import { authStore } from './authStore'

export const API_BASE = import.meta.env.VITE_API_BASE_URL || 'http://localhost:4001'

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
  const token = authStore.getTokenForPath(path)
  let res: Response
  try {
    const headers: Record<string, string> = {
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(options.headers as Record<string, string> | undefined),
    }
    // Só força JSON quando há body string — upload multipart não usa Content-Type aqui.
    if (!(options.body instanceof FormData) && !headers['Content-Type']) {
      headers['Content-Type'] = 'application/json'
    }
    res = await fetch(`${API_BASE}${path}`, {
      ...options,
      headers,
    })
  } catch {
    throw new ApiError(0, 'Não foi possível conectar ao servidor. Verifique sua internet ou tente novamente em instantes.')
  }
  // Nota: um 401 aqui não implica sessão Supabase inválida (pode ser só
  // "conta ainda não fez bootstrap") — quem decide deslogar é o Supabase
  // (expiração/refresh falho), não esta camada.
    if (!res.ok) {
    let message = `Erro ${res.status}`
    try {
      const body = await res.json()
      message = body.error || message
    } catch {
      // sem corpo JSON
    }
    // Legacy API strings — never show raw English to the lojista.
    if (/^database error$/i.test(String(message).trim())) {
      message =
        'Não foi possível salvar — conclua o cadastro da loja (Access Token do Mercado Pago) ou tente de novo.'
    }
    throw new ApiError(res.status, message)
  }
  if (res.status === 204) return undefined as T
  return res.json() as Promise<T>
}

/** Ramo do negócio. Cada um tem sua própria escada de planos, seu painel e
 * sua vitrine -- um assinante nunca enxerga o do outro. */
export type Vertical = 'ecommerce' | 'eletronicos'
/** Estilo de operação da loja — decide rótulos e preferências de funcionário. */
export type EstiloOperacao = 'restaurante' | 'loja'

/** Códigos de plano. `eletronica` é o único do ramo de assistência técnica;
 * os outros três formam a escada do ecommerce (ver `plan_code_allowed` no
 * backend, que impede um código pertencer aos dois ramos). */
export type PlanoCode = 'starter' | 'essential' | 'management' | 'premium' | 'eletronica'
export type MetodoPagamento = 'pix' | 'cartao' | 'cartao_parcelado'
export type BillingCycle = 'mensal' | 'semestral'

export interface BootstrapInput {
  loja_nome: string
  responsavel_nome: string
  whatsapp: string
  /** Senha em texto puro — vira Argon2 no backend só pro handoff do admin do tenant. */
  senha: string
}
export interface BootstrapOutput {
  id: string
  ja_existia: boolean
}

export interface AssinarPlanoInput {
  plano: PlanoCode
  metodo: MetodoPagamento
  /** mensal (default) | semestral (6 meses com 5% de desconto). */
  ciclo?: BillingCycle
  /** Cupom opcional — valor cobrado só no servidor. */
  cupom?: string
}
export interface AssinaturaCriada {
  id: string
  /** Always null for platform Assinar — payment is on-site (no MP redirect). */
  checkout_url: string | null
  pix_qr_code: string | null
  pix_qr_base64: string | null
  /** Homologação — permite simular pagamento. */
  sandbox?: boolean
  valor_mensal?: number
  valor_cobrado?: number
  /** `pix` | `card` | `done` */
  payment_step?: string
}

export interface PlatformPlan {
  code: PlanoCode
  name: string
  price_monthly: number
  tagline: string
  features: string[] | unknown
  highlight: boolean
  active: boolean
  sort_order: number
  /** Ramo a que o plano pertence -- assinar este plano é o que define o
   * vertical do tenant (resolvido server-side, ver plans::vertical_for). */
  vertical: Vertical
}

export interface PlatformContentItem {
  key: string
  value: string
}

export interface CouponPreview {
  code: string
  discount_type: 'fixed' | 'percent' | string
  discount_value: number
  duration_kind: string
  duration_days: number | null
  monthly_before: number
  monthly_after: number
}

export interface SuperadminWhoami {
  superadmin: true
  user_id: string
  email: string | null
}

export interface SuperadminOverview {
  lojas_ativas: number
  lojas_total: number
  mrr: number
  custos_mensais: number
  lucro_estimado: number
}

export interface SuperadminStore {
  id: string
  loja_nome: string
  email: string
  whatsapp: string
  slug: string | null
  plan_code: string | null
  valor_mensal: number | null
  status: string
  onboarding_status: string
  coupon_code: string | null
  created_at: string
  /** Desconto CORRENTE do assinante — snapshot mutável, independente do
   * cupom original (superadmin pode reduzir/restaurar sem afetar outros
   * assinantes do mesmo cupom). Exatamente um dos dois vem preenchido. */
  discount_percent: number | null
  discount_amount: number | null
  /** Vencimento da próxima renovação (ver billing.rs no backend). */
  next_billing_at: string | null
  /** Setado enquanto `status = 'pausado'` — prazo pra pagar sem perder cupom. */
  billing_grace_until: string | null
  /** Presente só em cancelamento voluntário (lojista) — ausente quando o
   * cancelamento veio da janela de tolerância de pagamento estourada. */
  cancelled_at: string | null
}

export interface AdjustDiscountOutput {
  discount_value: number
  original_discount_value: number
  valor_mensal: number
}

export interface SuperadminCost {
  id: string
  label: string
  amount_monthly: number
  notes: string
  active: boolean
}

export interface SuperadminCoupon {
  id: string
  code: string
  discount_type: string
  discount_value: number
  duration_kind: string
  duration_days: number | null
  max_redemptions: number | null
  redemptions: number
  active: boolean
  notes: string
}

/** Motor de IA da plataforma, em ranking de fallback (priority=1 é tentado primeiro por TODAS as assistentes). */
export interface SuperadminAiEngine {
  id: string
  label: string
  provider: 'openai' | 'openrouter'
  model: string
  priority: number
  enabled: boolean
}

export interface StatusAssinatura {
  /** Runtime may still send EN variants (canceled/cancelled/paused); MeuPlano normalizes. */
  status: string
  onboarding_status: 'aguardando_pagamento' | 'aguardando_onboarding' | 'provisionado'
  sandbox?: boolean
}

export type FormaPagamento = 'manual' | 'plataforma'
export type PlataformaPagamento = 'mercado_pago'
export type TipoDocumento = 'cnpj' | 'cpf'

export interface MeResponse {
  id: string
  loja_nome: string
  responsavel_nome: string
  whatsapp: string
  email: string
  /** `null` = conta criada, ainda sem plano escolhido — mostrar CTA pra /planos. */
  plano: PlanoCode | null
  valor_mensal: number | null
  billing_cycle: BillingCycle
  /** Runtime may still send EN variants (canceled/cancelled/paused); MeuPlano normalizes. */
  status: string
  gateway: string | null
  metodo_pagamento: string | null
  slug: string | null
  dominio: string | null
  onboarding_status: 'aguardando_pagamento' | 'aguardando_onboarding' | 'provisionado'
  tenant_id: string | null
  assinante_desde: string
  categoria: string | null
  endereco: string | null
  endereco_numero: string | null
  logo_url: string | null
  cor_principal: string | null
  documento: string | null
  tipo_documento: TipoDocumento | null
  vender_externamente: boolean
  vende_mais_18: boolean
  /** Vitrine: só aceita retirada no local (sem entrega). */
  apenas_retirada: boolean
  /** Ramo eletrônica: coleta do aparelho a reparar é cortesia. */
  coleta_gratis?: boolean
  /** Ramo eletrônica: entrega do aparelho reparado é cortesia. */
  entrega_reparado_gratis?: boolean
  /** Pagamento de pedidos de retirada só no ato da retirada na loja. */
  pagamento_na_retirada: boolean
  /** Entrega só com Pix já pago no checkout. */
  entrega_somente_pix: boolean
  /** Preferência: confirmação manual (sem QR Pix online). */
  pagamento_manual: boolean
  whatsapp_habilitado: boolean
  forma_pagamento: FormaPagamento
  plataforma_pagamento: PlataformaPagamento | null
  /** True when payment platform token is registered (never the secret). */
  has_plataforma_credenciais: boolean
  /** Masked Access Token for UI placeholder (e.g. APP_USR-••••••••abcdef). Never the full secret. */
  plataforma_credenciais_mask?: string | null
  layout_style: 'ufersin' | 'burgerbite' | 'burgerhouse' | 'editorial'
  instagram: string | null
  facebook: string | null
  coupon_code: string | null
  proxima_cobranca: string | null
  landing_headline: string | null
  landing_sub: string | null
  landing_badge: string | null
  landing_highlights: { title: string; desc: string }[] | null
  landing_texts: Record<string, string> | null
  /** Generic motor only: subscriber offers services besides products. */
  oferece_servicos: boolean
  /** Orders route to a dedicated kitchen screen instead of /admin/pedidos. */
  precisa_tela_cozinha: boolean
  /** Delivery done by the store's own motoboy queue instead of 3rd-party/99pop. */
  tem_motoboy_proprio: boolean
  /** Store will need a vendedor (PDV) staff account. */
  precisa_vendedor: boolean
  /** Guarda-chuva: a loja tem funcionário. QUAIS deles é decidido no admin da loja. */
  tem_funcionarios: boolean
  /** 'restaurante' | 'loja' — rótulo (garçom x vendedor) e o que aparece no admin. */
  estilo_operacao: EstiloOperacao
  /** Essential: rectangular hero image on landing (Management+ uses promo banners). */
  landing_hero_image_url: string | null
  cart_fab_style: 'sacola' | 'cart_icon'
  cart_fab_animate: boolean
  /** True se cancelar agora gera estorno automático (≤7 dias). */
  refund_eligible_on_cancel: boolean
  /** "ecommerce" (padrão) | "eletronicos" — decide onboarding e site. */
  vertical: 'ecommerce' | 'eletronicos'
  /** Quando oferece_servicos, também atende a domicílio (além de presencial). */
  atende_domicilio: boolean
  /** "manual" | "automatico" (Uber Direct) | null (ainda não decidiu). */
  entrega_terceirizada_modo: 'manual' | 'automatico' | null
}

export type ContractKind = 'platform_subscription' | 'checkout_compra_normal' | 'checkout_mais18'

export interface ContractCatalogItem {
  kind: ContractKind
  title: string
  description: string | null
  version: number | null
  version_status: string | null
  pandadoc_ready: boolean
}

export interface CfopOption {
  codigo: string
  descricao: string
  contexto: string
  is_default: boolean
}
export interface FiscalDefaults {
  cst_padrao: string | null
  csosn_padrao: string | null
  cest_padrao: string | null
  cclass_trib_padrao: string | null
}
export const FISCAL_ESCOPOS = [
  { value: 'padrao', label: 'Padrão (venda interna)' },
  { value: 'cpf_fora_estado', label: 'CPF fora do estado' },
  { value: 'cnpj_fora_estado_nao_contribuinte', label: 'CNPJ fora do estado — não contribuinte' },
  { value: 'cnpj_fora_estado_contribuinte', label: 'CNPJ fora do estado — contribuinte (revenda)' },
  { value: 'outro', label: 'Outro' },
] as const
export type FiscalEscopo = (typeof FISCAL_ESCOPOS)[number]['value']
/** Os 4 escopos obrigatórios pra `auto_emitir` ser permitido (ver
 * ecommerce/backend fiscal.rs::update_settings) -- "outro" é opcional. */
export const FISCAL_ESCOPOS_OBRIGATORIOS: FiscalEscopo[] = [
  'padrao',
  'cpf_fora_estado',
  'cnpj_fora_estado_nao_contribuinte',
  'cnpj_fora_estado_contribuinte',
]

export interface FiscalProfile {
  id: string
  nome: string
  cfop: string | null
  cst: string | null
  csosn: string | null
  cclass_trib: string | null
  is_default: boolean
  allowed_cfops: string[]
  escopo: FiscalEscopo
}
export interface FiscalProfileInput {
  nome: string
  cfop: string | null
  cst: string | null
  csosn: string | null
  cclass_trib: string | null
  allowed_cfops: string[]
  escopo: FiscalEscopo
}

/** Só os campos usados na UI -- o Jubilados devolve bem mais colunas
 * (reduções de IBS/CBS, tipo de alíquota etc.) que não renderizamos aqui. */
export interface ClassificacaoTributariaItem {
  codigo: string
  cst: string
  cstDescricao: string
  descricao: string
}
export interface DeliveryStatus {
  connected: boolean
  connected_at: string | null
}
export interface UberDirectInput {
  client_id: string
  client_secret: string
  customer_id: string
  pickup_city?: string
  pickup_state?: string
}
export interface FiscalConfigInput {
  cnpj: string
  razao_social: string
  nome_fantasia?: string
  inscricao_estadual?: string
  logradouro: string
  numero: string
  complemento?: string
  bairro: string
  municipio: string
  /** Código IBGE do município (FK real) -- `municipio` acima é só o nome
   * pro payload do Jubilados, quem valida é este código. */
  municipio_codigo_ibge: string
  uf: string
  cep: string
  regime_tributario: 'simples_nacional' | 'lucro_presumido' | 'lucro_real'
  crt: number
  ambiente: 'homologacao' | 'producao'
}

export interface FiscalTogglesConfig {
  emitir_produto: boolean
  emitir_servico: boolean
  codigo_servico_municipal?: string | null
  aliquota_iss?: number | null
  regime_especial_tributacao?: string | null
}

export interface FiscalStateOption {
  uf: string
  nome: string
}

export interface FiscalCityOption {
  codigo_ibge: string
  nome: string
}

export interface CertificadoStatus {
  valido: boolean
  titular: string | null
  validade: string | null
  dias_restantes: number | null
}

export interface OnboardingInput {
  nome_loja: string
  categoria?: string
  whatsapp?: string
  endereco: string
  endereco_numero?: string
  logo_url?: string
  cor_principal?: string
  banner_url?: string
  slug: string
  documento: string
  tipo_documento: TipoDocumento
  instagram?: string
  facebook?: string
  vender_externamente: boolean
  vende_mais_18?: boolean
  apenas_retirada?: boolean
  coleta_gratis?: boolean
  entrega_reparado_gratis?: boolean
  pagamento_na_retirada?: boolean
  entrega_somente_pix?: boolean
  pagamento_manual?: boolean
  oferece_servicos?: boolean
  precisa_tela_cozinha?: boolean
  tem_motoboy_proprio?: boolean
  entrega_terceirizada_modo?: 'manual' | 'automatico' | null
  precisa_vendedor?: boolean
  tem_funcionarios?: boolean
  estilo_operacao?: EstiloOperacao
  atende_domicilio?: boolean
  whatsapp_habilitado: boolean
  forma_pagamento?: FormaPagamento
  plataforma_pagamento?: PlataformaPagamento
  plataforma_credenciais?: Record<string, string>
  layout_style?: 'ufersin' | 'burgerbite' | 'burgerhouse' | 'editorial'
  vertical?: 'ecommerce' | 'eletronicos'
}
export interface OnboardingOutput {
  tenant_id: string
  slug: string
  admin_login_hint: string
}

export interface EditOnboardingInput {
  nome_loja?: string
  categoria?: string
  whatsapp?: string
  endereco?: string
  endereco_numero?: string
  logo_url?: string
  cor_principal?: string
  documento?: string
  tipo_documento?: TipoDocumento
  instagram?: string
  facebook?: string
  vender_externamente?: boolean
  vende_mais_18?: boolean
  apenas_retirada?: boolean
  coleta_gratis?: boolean
  entrega_reparado_gratis?: boolean
  pagamento_na_retirada?: boolean
  entrega_somente_pix?: boolean
  pagamento_manual?: boolean
  whatsapp_habilitado?: boolean
  forma_pagamento?: FormaPagamento
  plataforma_pagamento?: PlataformaPagamento
  plataforma_credenciais?: Record<string, string>
  layout_style?: 'ufersin' | 'burgerbite' | 'burgerhouse' | 'editorial'
  landing_headline?: string
  landing_sub?: string
  landing_badge?: string
  landing_highlights?: { title: string; desc: string }[]
  landing_texts?: Record<string, string>
  oferece_servicos?: boolean
  precisa_tela_cozinha?: boolean
  tem_motoboy_proprio?: boolean
  entrega_terceirizada_modo?: 'manual' | 'automatico' | null
  precisa_vendedor?: boolean
  tem_funcionarios?: boolean
  estilo_operacao?: EstiloOperacao
  atende_domicilio?: boolean
  landing_hero_image_url?: string
  cart_fab_style?: 'sacola' | 'cart_icon'
  cart_fab_animate?: boolean
}

export type CancelReasonCode = 'unexpected' | 'found_better' | 'other'

export interface CancelarAssinaturaInput {
  confirm: boolean
  /** Must be exactly `quero cancelar` (case-sensitive). */
  confirm_phrase: string
  reasons: CancelReasonCode[]
  competitor_note?: string
  other_note?: string
  note?: string
}

export interface CancelarAssinaturaResult {
  status: string
  refund_eligible?: boolean
  refund_status?: string
  refund_id?: string | null
}

function normalizePlan(p: PlatformPlan): PlatformPlan {
  const features = Array.isArray(p.features)
    ? p.features.map(String)
    : typeof p.features === 'string'
      ? (() => {
          try {
            const j = JSON.parse(p.features as string)
            return Array.isArray(j) ? j.map(String) : []
          } catch {
            return []
          }
        })()
      : []
  return { ...p, features }
}

export const api = {
  bootstrap: (input: BootstrapInput) => request<BootstrapOutput>('/api/auth/bootstrap', { method: 'POST', body: JSON.stringify(input) }),

  assinarPlano: (input: AssinarPlanoInput) => request<AssinaturaCriada>('/api/assinaturas', { method: 'POST', body: JSON.stringify(input) }),
  statusAssinatura: (id: string) => request<StatusAssinatura>(`/api/assinaturas/${id}/status`),
  simularPagamento: () =>
    request<StatusAssinatura>('/api/assinaturas/simular-pagamento', { method: 'POST', body: '{}' }),
  pagarCartao: (input: {
    card_number: string
    card_holder: string
    exp_month: string
    exp_year: string
    cvv: string
    auto_debit?: boolean
    card_token?: string
  }) =>
    request<StatusAssinatura>('/api/assinaturas/pagar-cartao', {
      method: 'POST',
      body: JSON.stringify(input),
    }),
  cancelarPendente: () =>
    request<{ status: string }>('/api/assinaturas/cancelar-pendente', { method: 'POST', body: '{}' }),

  listPublicPlans: async () => {
    const rows = await request<PlatformPlan[]>('/api/public/plans')
    return rows.map(normalizePlan)
  },
  listPublicContent: () => request<PlatformContentItem[]>('/api/public/content'),
  previewCoupon: (code: string, plano: PlanoCode) =>
    request<CouponPreview>('/api/public/coupons/preview', {
      method: 'POST',
      body: JSON.stringify({ code: code.trim().toUpperCase(), plano }),
    }),

  /** Gate do /dashboard — 403 se autenticado mas não é dono da plataforma. */
  // `tokenOverride`: CompletarConta.tsx chama isso logo após um login/cadastro
  // de LOJISTA pra checar "essa conta é secretamente admin?" — getTokenForPath
  // só manda o token da sessão superadmin pra rotas /api/superadmin (de
  // propósito, nunca mistura roles), então sem override o request sairia sem
  // Authorization nenhum (401 "missing authorization header" em vez do 403
  // esperado pra quem não é admin).
  superadminWhoami: (tokenOverride?: string) =>
    request<SuperadminWhoami>(
      '/api/superadmin/whoami',
      tokenOverride ? { headers: { Authorization: `Bearer ${tokenOverride}` } } : undefined,
    ),
  superadminOverview: () => request<SuperadminOverview>('/api/superadmin/overview'),
  /** Conta Mercado Pago DA SERVITRINE (recebe as assinaturas dos lojistas) — nunca a de um lojista. */
  superadminMercadoPagoStatus: () =>
    request<{ connected: boolean; connection_status: string | null }>('/api/superadmin/mercadopago/status'),
  superadminMercadoPagoOAuthStart: () =>
    request<{ authorize_url: string }>('/api/superadmin/mercadopago/oauth/start', { method: 'POST' }),
  superadminMercadoPagoOAuthDisconnect: () =>
    request<{ disconnected: boolean }>('/api/superadmin/mercadopago/oauth/disconnect', { method: 'POST' }),
  superadminStores: () => request<SuperadminStore[]>('/api/superadmin/stores'),
  superadminApplyStoreCoupon: (id: string, code: string) =>
    request<{ ok: boolean; code: string; valor_mensal: number }>(`/api/superadmin/stores/${id}/coupon`, {
      method: 'POST',
      body: JSON.stringify({ code }),
    }),
  /** Reduz/restaura o desconto de UM assinante (não mexe no cupom nem em
   * outros assinantes). Reflete no Mercado Pago pro PRÓXIMO ciclo — o
   * backend nunca cobra retroativo. */
  superadminAdjustStoreDiscount: (id: string, discount_value: number) =>
    request<AdjustDiscountOutput>(`/api/superadmin/stores/${id}/discount`, {
      method: 'PUT',
      body: JSON.stringify({ discount_value }),
    }),
  superadminPlans: async () => {
    const rows = await request<PlatformPlan[]>('/api/superadmin/plans')
    return rows.map(normalizePlan)
  },
  superadminCreatePlan: (body: {
    code: PlanoCode
    name: string
    price_monthly: number
    tagline?: string
    features?: string[]
    highlight?: boolean
    sort_order?: number
  }) => request<PlatformPlan>('/api/superadmin/plans', { method: 'POST', body: JSON.stringify(body) }),
  superadminUpdatePlan: (
    code: string,
    body: Partial<{
      name: string
      price_monthly: number
      tagline: string
      features: string[]
      highlight: boolean
      active: boolean
    }>,
  ) => request<PlatformPlan>(`/api/superadmin/plans/${code}`, { method: 'PUT', body: JSON.stringify(body) }),
  superadminUpsertContent: (key: string, value: string) =>
    request<{ ok: boolean }>('/api/superadmin/content', { method: 'PUT', body: JSON.stringify({ key, value }) }),
  superadminCosts: () => request<SuperadminCost[]>('/api/superadmin/costs'),
  superadminCreateCost: (body: { label: string; amount_monthly: number; notes?: string }) =>
    request<SuperadminCost>('/api/superadmin/costs', { method: 'POST', body: JSON.stringify(body) }),
  superadminCoupons: () => request<SuperadminCoupon[]>('/api/superadmin/coupons'),
  superadminCreateCoupon: (body: {
    code: string
    discount_type: 'fixed' | 'percent'
    discount_value: number
    duration_kind: 'timed' | 'lifetime_current_plan'
    duration_days?: number | null
    max_redemptions?: number | null
    notes?: string
  }) => request<{ id: string; code: string }>('/api/superadmin/coupons', { method: 'POST', body: JSON.stringify(body) }),
  superadminUpdateCoupon: (
    id: string,
    body: {
      code: string
      discount_type: 'fixed' | 'percent'
      discount_value: number
      duration_kind: 'timed' | 'lifetime_current_plan'
      duration_days?: number | null
      max_redemptions?: number | null
      notes?: string
      active: boolean
    },
  ) => request<{ id: string }>(`/api/superadmin/coupons/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  superadminDeleteCoupon: (id: string) =>
    request<void>(`/api/superadmin/coupons/${id}`, { method: 'DELETE' }),

  // Motores de IA da plataforma — proxy pro assistant-ia (ver
  // ufersin/backend/src/routes/assistant_ia.rs, seção "Motores de IA").
  superadminAiEngines: () => request<SuperadminAiEngine[]>('/api/superadmin/ai-engines'),
  superadminCreateAiEngine: (body: { label: string; provider: 'openai' | 'openrouter'; model: string }) =>
    request<SuperadminAiEngine>('/api/superadmin/ai-engines', { method: 'POST', body: JSON.stringify(body) }),
  superadminUpdateAiEngine: (id: string, body: Partial<{ label: string; model: string; enabled: boolean }>) =>
    request<SuperadminAiEngine>(`/api/superadmin/ai-engines/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  superadminDeleteAiEngine: (id: string) => request<void>(`/api/superadmin/ai-engines/${id}`, { method: 'DELETE' }),
  /** `ids` na ordem de prioridade desejada — índice 0 vira o novo motor padrão (topo do ranking). */
  superadminReorderAiEngines: (ids: string[]) =>
    request<SuperadminAiEngine[]>('/api/superadmin/ai-engines/order', { method: 'PUT', body: JSON.stringify({ ids }) }),

  me: () => request<MeResponse>('/api/me'),
  uploadLogo: (file: File) => {
    const fd = new FormData()
    fd.append('file', file)
    return request<{ url: string }>('/api/me/upload-logo', { method: 'POST', body: fd })
  },
  // Proxies autenticados pro assistant-ia (nunca chamado direto do
  // navegador — ver ufersin/backend/src/routes/assistant_ia.rs).
  assistantIaConfig: () => request<unknown>('/api/me/assistant-ia/config'),
  assistantIaSaveConfig: (config: unknown) =>
    request<unknown>('/api/me/assistant-ia/config', { method: 'PUT', body: JSON.stringify(config) }),
  assistantIaRagDocuments: () => request<unknown[]>('/api/me/assistant-ia/rag/documents'),
  assistantIaUploadRagDocument: (file: File) => {
    const fd = new FormData()
    fd.append('file', file)
    return request<unknown>('/api/me/assistant-ia/rag/documents', { method: 'POST', body: fd })
  },
  assistantIaDeleteRagDocument: (id: string) =>
    request<unknown>(`/api/me/assistant-ia/rag/documents/${id}`, { method: 'DELETE' }),
  /** Após updateUser no Supabase — sincroniza hash Argon2 + admin da loja. */
  mudarSenha: (senha: string) =>
    request<{ synced: boolean; pending_loja: boolean }>('/api/me/senha', {
      method: 'POST',
      body: JSON.stringify({ senha }),
    }),
  mudarPlano: (novo_plano: PlanoCode) =>
    request<{ plano: PlanoCode }>('/api/me/plano', { method: 'POST', body: JSON.stringify({ novo_plano }) }),
  cancelar: (input: CancelarAssinaturaInput) =>
    request<CancelarAssinaturaResult>('/api/me/cancelar', { method: 'POST', body: JSON.stringify(input) }),

  onboarding: (input: OnboardingInput) => request<OnboardingOutput>('/api/onboarding', { method: 'POST', body: JSON.stringify(input) }),
  editarOnboarding: (input: EditOnboardingInput) =>
    request<{ updated: boolean }>('/api/onboarding', { method: 'PUT', body: JSON.stringify(input) }),
  salvarFiscal: (input: FiscalConfigInput) =>
    request<{ jubilados_empresa_id: string }>('/api/onboarding/fiscal', {
      method: 'POST',
      body: JSON.stringify(input),
    }),
  getFiscal: () =>
    request<(FiscalConfigInput & { jubilados_empresa_id: string }) | null>('/api/onboarding/fiscal'),
  getFiscalToggles: () => request<FiscalTogglesConfig>('/api/onboarding/fiscal/toggles'),
  salvarFiscalToggles: (input: FiscalTogglesConfig) =>
    request<void>('/api/onboarding/fiscal/toggles', { method: 'PUT', body: JSON.stringify(input) }),
  getDeliveryStatus: () => request<DeliveryStatus>('/api/onboarding/delivery'),
  conectarUberDirect: (input: UberDirectInput) =>
    request<DeliveryStatus>('/api/onboarding/delivery', { method: 'POST', body: JSON.stringify(input) }),
  cfops: {
    list: () => request<CfopOption[]>('/api/onboarding/cfops'),
    search: (q: string) => request<CfopOption[]>(`/api/onboarding/cfops/search?q=${encodeURIComponent(q)}`),
    add: (codigo: string) =>
      request<CfopOption[]>('/api/onboarding/cfops', { method: 'POST', body: JSON.stringify({ codigo }) }),
    setDefault: (codigo: string) =>
      request<CfopOption[]>('/api/onboarding/cfops/default', { method: 'POST', body: JSON.stringify({ codigo }) }),
    remove: (codigo: string) =>
      request<CfopOption[]>('/api/onboarding/cfops/remove', { method: 'POST', body: JSON.stringify({ codigo }) }),
  },
  fiscalProfiles: {
    list: () => request<FiscalProfile[]>('/api/onboarding/fiscal-profiles'),
    create: (input: FiscalProfileInput) =>
      request<FiscalProfile[]>('/api/onboarding/fiscal-profiles', { method: 'POST', body: JSON.stringify(input) }),
    update: (id: string, input: FiscalProfileInput) =>
      request<FiscalProfile[]>(`/api/onboarding/fiscal-profiles/${id}`, { method: 'PUT', body: JSON.stringify(input) }),
    delete: (id: string) =>
      request<FiscalProfile[]>(`/api/onboarding/fiscal-profiles/${id}`, { method: 'DELETE' }),
    setDefault: (id: string) =>
      request<FiscalProfile[]>(`/api/onboarding/fiscal-profiles/${id}/default`, { method: 'PUT' }),
  },
  getFiscalDefaults: () => request<FiscalDefaults>('/api/onboarding/fiscal-defaults'),
  salvarFiscalDefaults: (input: FiscalDefaults) =>
    request<FiscalDefaults>('/api/onboarding/fiscal-defaults', { method: 'POST', body: JSON.stringify(input) }),
  classificacaoTributaria: () =>
    request<{ itens: ClassificacaoTributariaItem[] }>('/api/onboarding/classificacao-tributaria'),
  fiscalStates: () => request<FiscalStateOption[]>('/api/fiscal/states'),
  fiscalCities: (uf: string) => request<FiscalCityOption[]>(`/api/fiscal/states/${uf}/cities`),
  uploadCertificadoFiscal: (file: File, senha: string) => {
    const form = new FormData()
    form.append('certificado', file)
    form.append('senha', senha)
    return request<CertificadoStatus>('/api/onboarding/fiscal/certificado', { method: 'POST', body: form })
  },
  getCertificadoStatus: () => request<CertificadoStatus | null>('/api/onboarding/fiscal/certificado/status'),
  getCscStatus: () => request<{ salvo: boolean }>('/api/onboarding/fiscal/csc'),
  salvarCsc: (csc_id: string, csc_token: string) =>
    request<{ salvo: boolean }>('/api/onboarding/fiscal/csc', {
      method: 'POST',
      body: JSON.stringify({ csc_id, csc_token }),
    }),
  mercadoPagoOAuthStart: () =>
    request<{ authorize_url: string }>('/api/mercadopago/oauth/start', { method: 'POST' }),
  mercadoPagoOAuthDisconnect: () =>
    request<{ disconnected: boolean }>('/api/mercadopago/oauth/disconnect', { method: 'POST' }),

  contratosCatalog: () => request<ContractCatalogItem[]>('/api/public/contratos/catalog'),
  contratosAccept: (kind: ContractKind, channel = 'checkbox') =>
    request<{ id: string; kind: string; accepted: boolean }>('/api/contratos/accept', {
      method: 'POST',
      body: JSON.stringify({ kind, channel }),
    }),
  contratosMe: () =>
    request<
      Array<{
        id: string
        kind: string
        status: string
        pandadoc_share_link: string | null
        signed_at: string | null
      }>
    >('/api/contratos/me'),
  superadminIntegrations: () => request<PlatformIntegrationsData>('/api/superadmin/integrations'),
  superadminIntegrationUpdate: (code: string, body: { enabled: boolean; mode: string; config: Record<string, string>; secrets: Record<string, string> }) =>
    request<PlatformIntegrationsData>(`/api/superadmin/integrations/${code}`, { method: 'PUT', body: JSON.stringify(body) }),
  superadminIntegrationTest: (code: string) =>
    request<{ ok: boolean; mode: string; message: string }>(`/api/superadmin/integrations/${code}/test`, { method: 'POST' }),
  superadminIntegrationTenant: (code: string, tenantId: string, enabled: boolean) =>
    request<PlatformIntegrationsData>(`/api/superadmin/integrations/${code}/tenants/${tenantId}`, { method: 'PUT', body: JSON.stringify({ enabled }) }),
  superadminIntegrationLogs: (code: string) =>
    request<PlatformIntegrationLog[]>(`/api/superadmin/integrations-logs?code=${encodeURIComponent(code)}`),
}

export interface PlatformIntegration {
  code: string
  name: string
  category: string
  enabled: boolean
  mode: 'simulado' | 'real'
  config: Record<string, string>
  secrets_saved: string[]
  last_status: string | null
  last_message: string | null
  last_checked_at: string | null
}
export interface PlatformIntegrationsData {
  integrations: PlatformIntegration[]
  tenants: { id: string; slug: string; name: string; status: string; integrations: Record<string, boolean> }[]
}
export interface PlatformIntegrationLog {
  id: string
  code: string
  direction: string
  operation: string
  mode: string
  ok: boolean
  request: unknown
  response: unknown
  error: string | null
  created_at: string
  tenant_slug: string | null
}

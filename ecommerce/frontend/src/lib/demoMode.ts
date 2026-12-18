import { getCachedTenantConfig, resolveTenantSlug, resetTenantConfigCache } from './tenantConfig'

export type PlanoCode = 'starter' | 'essential' | 'management' | 'premium'

export type DemoStaffRole = 'admin' | 'motoboy' | 'vendedor'

export interface DemoStaffSession {
  role: DemoStaffRole
  token: string
  name: string
}

// Modo demo da plataforma Rodoletas: uma aba inteira passa a rodar 100%
// em cima do modo demonstração já existente (localApi.ts/localData.ts —
// o mesmo usado quando o site sobe sem VITE_SUPABASE_URL configurada),
// sem precisar de nenhum backend rodando. Ativado por /demo-entrar (ver
// pages/DemoEntrar.tsx), guardado em sessionStorage — só essa aba, só até
// fechar; nunca vaza pra uma aba normal usando o backend de verdade.
const ACTIVE_KEY = 'rodoletas_demo_active'
const PLANO_KEY = 'rodoletas_demo_plano'
/** Sessão staff da demo — sessionStorage only (nunca localStorage / zustand persist). */
const STAFF_KEY = 'rodoletas_demo_staff'

export function activateDemoMode(plano: PlanoCode) {
  sessionStorage.setItem(ACTIVE_KEY, 'true')
  sessionStorage.setItem(PLANO_KEY, plano)
  // NÃO limpa servitrine_loja_tenant_slug em localStorage: a demo iframe (/loja)
  // compartilha origem com o admin real — wipe global derrubava lojistas
  // e deixava /admin/login com Entrar disabled (!tenantSlug).
  // resolveTenantSlug() já ignora slug persistido enquanto a flag de demo
  // estiver ativa nesta aba.
  resetTenantConfigCache()
}

export function isDemoModeActive(): boolean {
  if (typeof window === 'undefined') return false
  if (sessionStorage.getItem(ACTIVE_KEY) !== 'true') return false
  // Só ?tenant= explícito na URL cancela o modo demo (vitrine real).
  // Slug persistido em localStorage NÃO cancela — era o bug de produção.
  try {
    const q = new URLSearchParams(window.location.search).get('tenant')?.trim()
    if (q) return false
  } catch {
    /* ignore */
  }
  return true
}

/**
 * Autenticação staff da demo pública — só sessionStorage desta aba.
 * Nunca chama useAdminAuth/useMotoboyAuth/useVendedorAuth (localStorage
 * compartilhado com a loja real / iframe same-origin).
 */
export function setDemoStaffSession(session: DemoStaffSession) {
  if (typeof window === 'undefined') return
  try {
    sessionStorage.setItem(STAFF_KEY, JSON.stringify(session))
  } catch {
    /* ignore */
  }
}

export function clearDemoStaffSession() {
  if (typeof window === 'undefined') return
  try {
    sessionStorage.removeItem(STAFF_KEY)
  } catch {
    /* ignore */
  }
}

export function getDemoStaffSession(): DemoStaffSession | null {
  if (!isDemoModeActive()) return null
  try {
    const raw = sessionStorage.getItem(STAFF_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as Partial<DemoStaffSession>
    if (
      (parsed.role === 'admin' || parsed.role === 'motoboy' || parsed.role === 'vendedor') &&
      typeof parsed.token === 'string' &&
      parsed.token &&
      typeof parsed.name === 'string'
    ) {
      return { role: parsed.role, token: parsed.token, name: parsed.name }
    }
  } catch {
    /* ignore */
  }
  return null
}

export function getDemoPlano(): PlanoCode | null {
  const p = typeof window !== 'undefined' ? sessionStorage.getItem(PLANO_KEY) : null
  return p === 'starter' || p === 'essential' || p === 'management' || p === 'premium' ? p : null
}

/** Ordem crescente de plano — usada pra "este plano já libera aquele recurso?".
 * Starter é o novo degrau de entrada, abaixo de Essential (mesma operação
 * básica de loja, só sem notificação automática de WhatsApp — ver
 * ecommerce/backend/migrations/0062_starter_plan.sql). */
const PLAN_ORDER: PlanoCode[] = ['starter', 'essential', 'management', 'premium']

/** `atual` inclui o recurso exigido por `required`? */
export function planoAtLeast(atual: PlanoCode | null | undefined, required: PlanoCode): boolean {
  if (!atual) return false
  return PLAN_ORDER.indexOf(required) <= PLAN_ORDER.indexOf(atual)
}

/** Demo: usa plano da sessionStorage. Fora dela, não restringe (use planoAtLeast + tenantConfig). */
export function planoIncludes(recurso: PlanoCode): boolean {
  const atual = getDemoPlano()
  if (!atual) return true
  return planoAtLeast(atual, recurso)
}

/** Plano efetivo da vitrine: demo session OU tenantConfig.plano. */
export function storefrontPlano(tenantPlano?: PlanoCode | null): PlanoCode {
  if (isDemoModeActive()) return getDemoPlano() ?? 'essential'
  return tenantPlano === 'management' || tenantPlano === 'premium' || tenantPlano === 'essential' || tenantPlano === 'starter'
    ? tenantPlano
    : 'essential'
}

/** Management/Premium: carrossel de banners de promoção. Starter/Essential: não. */
export function hasPromoBanners(tenantPlano?: PlanoCode | null): boolean {
  return planoAtLeast(storefrontPlano(tenantPlano), 'management')
}

/** Starter/Essential: card de imagem do hero (landing_hero_image_url), sem
 * promo admin -- mesma vitrine simplificada pros dois planos de entrada.
 * Tenants demo seedados (`demo-ecommerce`/`demo-eletronica`) são sempre
 * sintetizados com `plano: 'premium'` (ver PREVIEW_TENANT_CONFIG em
 * tenantConfig.ts) pra destravar o resto do painel/admin na demo -- isso
 * também cortava o card de Hero de propósito (nunca era essa a intenção,
 * só um efeito colateral), então força o card aqui mesmo sendo "premium". */
export function isEssentialStorefront(tenantPlano?: PlanoCode | null): boolean {
  return !hasPromoBanners(tenantPlano) || isSeededDemoTenant()
}

/** Cupons (checkout + /cliente/cupons): Management/Premium. Starter/Essential não geram cupons. */
export function storefrontAllowsCoupons(tenantPlano?: PlanoCode | null): boolean {
  return !isEssentialStorefront(tenantPlano)
}

// Demo real seedada (Postgres de verdade, ver ecommerce/backend/src/seed.rs
// ::seed_demo_tenants) -- diferente do modo mock acima (isDemoModeActive),
// que roda 100% em localStorage sem backend. Esses dois slugs são tenants
// reais no banco; a única coisa que os torna "demo" é que escrita de
// visitante NUNCA chega no Postgres (ver isSeededDemoTenant() abaixo,
// consumido pelos pontos únicos de rede em lib/api.ts: request()/rpc()).
const SEEDED_DEMO_SLUGS = ['demo-ecommerce', 'demo-eletronica']

export function isSeededDemoTenant(): boolean {
  return SEEDED_DEMO_SLUGS.includes(resolveTenantSlug().trim().toLowerCase())
}

/**
 * Escrita de visitante na demo seedada nunca chega no Postgres: os pontos
 * únicos de rede (lib/api.ts request()/rpc()) chamam isto em vez de
 * bater no backend, e devolvem o resultado direto pra UI atualizar
 * otimisticamente. Como o backend nunca grava nada, qualquer refetch real
 * (trocar de tela, recarregar) volta pro dado seedado -- sem precisar de
 * nenhuma camada extra de merge no read.
 * ponytail: fake id/timestamps só, sem persistir em localStorage entre
 * remounts da mesma tela -- suficiente pro requisito ("some sempre que
 * troca de tela"); se algum fluxo precisar sobreviver a um remount na
 * MESMA tela, adicionar um cache em sessionStorage aqui.
 */
export function simulateDemoWrite<T>(body?: BodyInit | null): T {
  let parsed: Record<string, unknown> = {}
  if (typeof body === 'string') {
    try {
      const j = JSON.parse(body)
      if (j && typeof j === 'object') parsed = j as Record<string, unknown>
    } catch {
      /* body não é JSON (ex: upload de imagem) — devolve objeto vazio mesmo */
    }
  }
  return {
    id: parsed.id ?? `demo-${Math.random().toString(36).slice(2)}`,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
    ...parsed,
  } as T
}

/** RPCs de mutação do admin/cliente — bloqueadas na demo seedada (ver
 * simulateDemoWrite). Prefixo fechado de propósito: lista/leitura (list_,
 * get_, financeiro, timeseries...) nunca bate aqui, passa direto pro
 * Supabase normalmente. */
const MUTATING_RPC_PREFIXES = [
  'admin_create_',
  'admin_update_',
  'admin_delete_',
  'admin_pay_',
  'admin_save_',
  'admin_set_',
  'admin_check_birthday_',
  'customer_register',
  'customer_claim_coupon',
  'customer_toggle_favorite',
]

export function isMutatingDemoRpc(fn: string): boolean {
  return MUTATING_RPC_PREFIXES.some((p) => fn.startsWith(p))
}

/**
 * Nome da marca na vitrine/admin.
 * - Demo pública → Servitrine
 * - Assinante Servitrine → loja_nome do onboarding
 * - Sem nome ainda → slug ou "Minha loja" (nunca um nome de loja de terceiros)
 */
export function brandName(lojaNome?: string | null): string {
  if (isDemoModeActive()) return 'Servitrine'
  const arg = lojaNome?.trim()
  if (arg) return arg
  const cached = getCachedTenantConfig()
  if (cached.loja_nome?.trim()) return cached.loja_nome.trim()
  const slug = cached.slug?.trim() || resolveTenantSlug()
  if (slug) return slug
  return 'Minha loja'
}

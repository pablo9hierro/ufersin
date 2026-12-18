import { createClient, type SupabaseClient } from '@supabase/supabase-js'
import { resolveTenantSlug } from './tenantConfig'

const url = (import.meta.env.VITE_SUPABASE_URL as string | undefined)?.trim()
const anonKey = (import.meta.env.VITE_SUPABASE_ANON_KEY as string | undefined)?.trim()

/** false = build sem as envs do Supabase (ex.: demo /loja embutida na
 * Rodoletas, que roda em modo local via USE_LOCAL_DB — ver api.ts). */
export const supabaseConfigured = Boolean(url && anonKey)

if (!supabaseConfigured) {
  console.warn(
    'VITE_SUPABASE_URL / VITE_SUPABASE_ANON_KEY não configuradas — chamadas diretas ao Supabase vão falhar (cai em modo demonstração se USE_LOCAL_DB).'
  )
}

// createClient() joga "supabaseUrl is required" se a URL vier vazia e
// derruba o SPA inteiro (tela preta) — mesmo bug já corrigido no client
// Supabase da Rodoletas (frontend/src/lib/supabaseClient.ts). Placeholder
// inerte só pra o módulo carregar; nunca usado pra dado real quando
// !supabaseConfigured (ver USE_LOCAL_DB em api.ts).
//
// Schema dedicado da loja dentro do mesmo projeto Supabase compartilhado
// — isolado dos schemas de outras lojas. Renomeado de `ufersin` pra
// `servitrine` (ver supabase/servitrine-migration/0001_bootstrap_servitrine_schema.sql);
// os schemas antigos `sunset`/`ufersin` nunca devem ser tocados por aqui.
// Só mude via VITE_SUPABASE_SCHEMA se precisar apontar deliberadamente pra
// outro schema.
//
// Auth GoTrue DESLIGADA de propósito: staff da loja usa JWT motor +
// Zustand (`servitrine_loja_admin_auth` etc.). Persistência Auth aqui
// cruzava a sessão da plataforma Servitrine (mesmo projeto Supabase /
// mesma origin /loja) via `sb-*-auth-token` compartilhado.
/** Storage inerte — zero leitura/escrita em localStorage/sessionStorage. */
const noopAuthStorage = {
  getItem: (_key: string) => null as string | null,
  setItem: (_key: string, _value: string) => {},
  removeItem: (_key: string) => {},
}

export const LOJA_SUPABASE_STORAGE_KEY = 'servitrine_loja_supabase_noauth'

export const supabase: SupabaseClient = createClient(
  url || 'https://placeholder.supabase.co',
  anonKey || 'eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.placeholder',
  {
    db: { schema: import.meta.env.VITE_SUPABASE_SCHEMA || 'servitrine' },
    // As funções públicas do banco (cupons, promoções, aparência) são isoladas
    // por loja: o slug da vitrine vai em todo request.
    global: {
      fetch: (input, init) => {
        const headers = new Headers(init?.headers)
        const slug = resolveTenantSlug().trim()
        if (slug) headers.set('x-tenant-slug', slug)
        return fetch(input, { ...init, headers })
      },
    },
    auth: {
      persistSession: false,
      autoRefreshToken: false,
      detectSessionInUrl: false,
      storage: noopAuthStorage,
      storageKey: LOJA_SUPABASE_STORAGE_KEY,
    },
  },
)

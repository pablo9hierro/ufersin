import { useSyncExternalStore } from 'react'
import type { Session } from '@supabase/supabase-js'
import {
  clearPlatformAuthKey,
  clientForRole,
  supabaseConfigured,
  supabaseLojista,
  supabaseSuperadmin,
  type AuthRole,
} from './supabaseClient'

// Duas sessões independentes — lojista e superadmin NÃO compartilham
// storage. Logout/login de um nunca apaga o outro (salvo se o mesmo
// user_id tiver caído no slot errado após o sign-in).
// Também nunca toca keys do ecommerce (`servitrine_loja_*` / `sonset_*`).

let lojistaSession: Session | null = null
let superadminSession: Session | null = null
let ready = false
const listeners = new Set<() => void>()

function emit() {
  listeners.forEach((l) => l())
}

function markReady() {
  ready = true
  emit()
}

async function bootstrap() {
  if (!supabaseConfigured) {
    markReady()
    return
  }
  const [l, s] = await Promise.all([
    supabaseLojista.auth.getSession(),
    supabaseSuperadmin.auth.getSession(),
  ])
  lojistaSession = l.data.session
  superadminSession = s.data.session
  markReady()

  supabaseLojista.auth.onAuthStateChange((_event, session) => {
    lojistaSession = session
    markReady()
  })
  supabaseSuperadmin.auth.onAuthStateChange((_event, session) => {
    superadminSession = session
    markReady()
  })
}

void bootstrap()

/**
 * Sessão “ativa” pra UI genérica: prefira a role da rota atual quando
 * ambas existem — evita dashboard/superadmin “virar” lojista (ou o
 * contrário) só porque as duas keys estão preenchidas na mesma origin.
 */
function activeSession(): Session | null {
  if (typeof window !== 'undefined') {
    const path = window.location.pathname
    if (
      path.startsWith('/dashboard') ||
      path.startsWith('/lojas') ||
      path.startsWith('/layout') ||
      path.startsWith('/cupons')
    ) {
      return superadminSession ?? lojistaSession
    }
    if (
      path.startsWith('/meu-plano') ||
      path.startsWith('/trocar-senha') ||
      path.startsWith('/redefinir-senha') ||
      path.startsWith('/onboarding') ||
      path.startsWith('/assinar') ||
      path.startsWith('/completar-conta')
    ) {
      return lojistaSession ?? superadminSession
    }
  }
  // Empate / landing: superadmin primeiro só se for o único; senão lojista.
  if (superadminSession && !lojistaSession) return superadminSession
  return lojistaSession ?? superadminSession
}

export const authStore = {
  getSession: () => activeSession(),
  getLojistaSession: () => lojistaSession,
  getSuperadminSession: () => superadminSession,
  getToken: () => activeSession()?.access_token ?? null,
  getTokenForRole: (role: AuthRole) =>
    (role === 'superadmin' ? superadminSession : lojistaSession)?.access_token ?? null,
  /** Token certo pra cada família de rota — nunca misturar roles.
   * `/api/superadmin/*` prefere a sessão superadmin, mas cai pro token
   * lojista quando ela ainda não existe — é o único jeito de checar "essa
   * conta lojista é secretamente admin?" (Login.tsx, sessionHome.ts,
   * Dashboard.tsx chamam whoami sem token explícito). O backend sempre
   * confere `platform_admins` pelo `sub` do JWT, então mandar o token
   * lojista aqui não vaza nada — só permite a promoção acontecer; sem
   * esse fallback, whoami saía sem Authorization nenhum (401) e a conta
   * nunca conseguia entrar em /dashboard, ficando presa num loop de
   * redirect entre /dashboard, /meu-plano e /completar-conta. */
  getTokenForPath: (path: string) => {
    if (path.startsWith('/api/superadmin')) {
      return superadminSession?.access_token ?? lojistaSession?.access_token ?? null
    }
    return lojistaSession?.access_token ?? superadminSession?.access_token ?? null
  },
  isReady: () => ready,
  isAuthenticated: () => lojistaSession != null || superadminSession != null,
  signOut: async (role?: AuthRole) => {
    // O estado local (session em memória + localStorage) SEMPRE precisa
    // limpar, mesmo se a chamada de rede/storage do supabase-js falhar
    // (ex.: exceção de storage em aba anônima/navegador restrito no
    // celular) — sem o try/catch, uma falha aqui deixava a UI "presa"
    // logada, porque nem o estado local zerava nem quem chamou signOut()
    // chegava a navegar pra fora da página.
    if (role) {
      try {
        // scope local: não revoga refresh no servidor (outras abas/apps ok).
        await clientForRole(role).auth.signOut({ scope: 'local' })
      } catch {
        /* segue pra limpar o estado local de qualquer forma */
      }
      clearPlatformAuthKey(role)
      if (role === 'superadmin') superadminSession = null
      else lojistaSession = null
      markReady()
      return
    }
    if (lojistaSession) {
      try {
        await supabaseLojista.auth.signOut({ scope: 'local' })
      } catch {
        /* segue pra limpar o estado local de qualquer forma */
      }
      clearPlatformAuthKey('lojista')
      lojistaSession = null
    } else if (superadminSession) {
      try {
        await supabaseSuperadmin.auth.signOut({ scope: 'local' })
      } catch {
        /* segue pra limpar o estado local de qualquer forma */
      }
      clearPlatformAuthKey('superadmin')
      superadminSession = null
    }
    markReady()
  },
  /**
   * Grava a sessão no slot da role. Só limpa o outro slot se ele estiver
   * com o MESMO user_id (login caiu no cliente errado) — nunca apaga a
   * sessão de outra identidade, nem keys do /loja.
   */
  placeSession: async (role: AuthRole, session: Session) => {
    const target = clientForRole(role)
    await target.auth.setSession({
      access_token: session.access_token,
      refresh_token: session.refresh_token,
    })
    const other = role === 'superadmin' ? supabaseLojista : supabaseSuperadmin
    const otherSession = role === 'superadmin' ? lojistaSession : superadminSession
    if (otherSession?.user?.id === session.user.id) {
      await other.auth.signOut({ scope: 'local' })
      clearPlatformAuthKey(role === 'superadmin' ? 'lojista' : 'superadmin')
    }
  },
  subscribe: (listener: () => void) => {
    listeners.add(listener)
    return () => listeners.delete(listener)
  },
}

export function useSession() {
  return useSyncExternalStore(authStore.subscribe, authStore.getSession)
}

export function useLojistaSession() {
  return useSyncExternalStore(authStore.subscribe, authStore.getLojistaSession)
}

export function useSuperadminSession() {
  return useSyncExternalStore(authStore.subscribe, authStore.getSuperadminSession)
}

export function useIsAuthenticated() {
  return useSyncExternalStore(authStore.subscribe, authStore.isAuthenticated)
}

export function useAuthReady() {
  return useSyncExternalStore(authStore.subscribe, authStore.isReady)
}

export function useEmailConfirmed() {
  const s = useSession()
  return s ? Boolean(s.user.email_confirmed_at) : undefined
}

// Rotas novas do motor (integrações, estoque, CRM, impressão, importação, MCP).
// Sempre autenticadas com a sessão do admin da loja.
import { useCallback, useEffect, useState } from 'react'
import { useAdminAuth } from '../store/adminAuth'
import { ApiError } from './apiError'
import { API_BASE } from './api'

export async function hub<T>(path: string, options: { method?: string; body?: unknown; form?: FormData } = {}): Promise<T> {
  const token = useAdminAuth.getState().token
  let res: Response
  try {
    res = await fetch(`${API_BASE}${path}`, {
      method: options.method ?? (options.body !== undefined || options.form ? 'POST' : 'GET'),
      headers: {
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...(options.body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      },
      body: options.form ?? (options.body !== undefined ? JSON.stringify(options.body) : undefined),
    })
  } catch {
    throw new ApiError(0, 'Não foi possível conectar ao servidor.')
  }
  const text = await res.text()
  let data: unknown = null
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    data = null
  }
  if (!res.ok) {
    throw new ApiError(res.status, (data as { error?: string } | null)?.error ?? `Erro ${res.status}`)
  }
  return data as T
}

export const errorText = (e: unknown) => (e instanceof Error ? e.message : 'Algo deu errado.')

/** Carrega um recurso do motor e permite recarregar/substituir. */
export function useHub<T>(path: string) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  const reload = useCallback(async () => {
    try {
      setData(await hub<T>(path))
      setError(null)
    } catch (e) {
      setError(errorText(e))
    }
  }, [path])
  useEffect(() => {
    void reload()
  }, [reload])
  return { data, setData, error, setError, reload }
}

/** Executa uma ação mostrando carregamento e erro. */
export function useAction() {
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState<string | null>(null)
  const run = async (key: string, fn: () => Promise<string | void>) => {
    setBusy(key)
    setError(null)
    setDone(null)
    try {
      const message = await fn()
      if (message) setDone(message)
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(null)
    }
  }
  return { busy, error, done, run }
}

export const brl = (v: number) => v.toLocaleString('pt-BR', { style: 'currency', currency: 'BRL' })
export const when = (v: string) => new Date(v).toLocaleString('pt-BR')

import { useEffect, useRef, useState } from 'react'
import { Loader2, Smartphone, Unplug } from 'lucide-react'
import { ApiError } from '../../lib/apiError'
import { classifyWaState, extractWaState } from '../../lib/whatsappGate'
import { emitWhatsAppGateChange } from '../../lib/whatsappGateEvents'
import type { WhatsAppConnect } from '../../types'

function friendlyWhatsAppError(err: unknown, fallback: string): string {
  if (!(err instanceof ApiError)) return fallback
  const m = err.message || ''
  if (/invalid or expired token|missing authorization|unauthorized/i.test(m)) {
    return 'Sua sessão expirou. Saia e entre de novo no painel.'
  }
  if (/não está disponível no plano/i.test(m)) {
    return 'WhatsApp não está liberado no plano atual desta loja.'
  }
  return m || fallback
}

function infoOf(data: unknown): { mode: string | null; message: string | null } {
  const d = (data ?? {}) as { mode?: string | null; message?: string }
  return { mode: d.mode ?? null, message: d.message ?? null }
}

export default function WhatsAppConnection({
  api,
  onConnected,
  onDisconnected,
}: {
  api: {
    status: () => Promise<unknown>
    connect: () => Promise<WhatsAppConnect>
    logout: () => Promise<void>
  }
  onConnected?: () => void
  onDisconnected?: () => void
}) {
  const [status, setStatus] = useState<string | null>(null)
  const [loadingStatus, setLoadingStatus] = useState(true)
  const [connecting, setConnecting] = useState(false)
  const [disconnecting, setDisconnecting] = useState(false)
  const [info, setInfo] = useState<{ mode: string | null; message: string | null }>({ mode: null, message: null })
  const [error, setError] = useState<string | null>(null)
  const wasConnected = useRef(false)

  const loadStatus = async (): Promise<string | null> => {
    setLoadingStatus(true)
    setError(null)
    try {
      const data = await api.status()
      const s = extractWaState(data)
      setStatus(s)
      setInfo(infoOf(data))
      const verdict = classifyWaState(s)
      // Only emit definitive open/closed — never on connecting / unknown / errors.
      // Spurious open↔connecting flips were flickering the AdminLayout gate.
      if (verdict === 'open') {
        if (!wasConnected.current) {
          wasConnected.current = true
          emitWhatsAppGateChange(true)
          onConnected?.()
        }
      } else if (verdict === 'closed' && wasConnected.current) {
        wasConnected.current = false
        emitWhatsAppGateChange(false)
      }
      return s
    } catch (err) {
      setError(friendlyWhatsAppError(err, 'Não foi possível consultar o status.'))
      setStatus(null)
      // Do NOT emit disconnect on network/401 blips.
      return null
    } finally {
      setLoadingStatus(false)
    }
  }

  useEffect(() => {
    loadStatus()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const connected = status === 'open'

  const connect = async () => {
    setConnecting(true)
    setError(null)
    try {
      await api.connect()
      await loadStatus()
    } catch (err) {
      setError(friendlyWhatsAppError(err, 'Não foi possível ativar o WhatsApp.'))
    } finally {
      setConnecting(false)
    }
  }

  const disconnect = async () => {
    setDisconnecting(true)
    setError(null)
    try {
      await api.logout()
      wasConnected.current = false
      setStatus('close')
      // Immediate gate re-lock (Configurações logout / manual disconnect).
      // Do not re-poll status here: a stale "open" would briefly unlock, and
      // AdminLayout replaces this tree with OnboardingGate on the event.
      emitWhatsAppGateChange(false)
      onDisconnected?.()
    } catch (err) {
      setError(friendlyWhatsAppError(err, 'Não foi possível desconectar.'))
    } finally {
      setDisconnecting(false)
    }
  }

  return (
    <div className="w-full max-w-sm mx-auto bg-son-surface border border-white/10 rounded-2xl p-6 space-y-4 text-left">
      <div className="flex items-center justify-between">
        <span className="text-sm text-son-silver-dim">WhatsApp Business (Meta)</span>
        {loadingStatus ? (
          <Loader2 className="w-4 h-4 animate-spin text-son-silver-dim" />
        ) : (
          <span className={`text-sm font-semibold ${connected ? 'text-green-500' : 'text-son-silver-dim'}`}>
            {connected ? (info.mode === 'simulado' ? 'Ativo (simulado)' : 'Ativo') : 'Inativo'}
          </span>
        )}
      </div>

      {error && <p className="error-msg">{error}</p>}
      {info.message && <p className="text-xs text-son-silver-dim">{info.message}</p>}

      <div className="flex gap-2">
        <button onClick={connect} disabled={connecting} className="btn-secondary flex-1 text-sm py-2">
          {connecting ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Smartphone className="w-3.5 h-3.5" />}
          {connected ? 'Atualizar' : 'Ativar'}
        </button>
        <button
          onClick={disconnect}
          disabled={disconnecting || !connected}
          className="btn-secondary flex-1 text-sm py-2"
        >
          {disconnecting ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Unplug className="w-3.5 h-3.5" />}
          Desativar
        </button>
      </div>
    </div>
  )
}

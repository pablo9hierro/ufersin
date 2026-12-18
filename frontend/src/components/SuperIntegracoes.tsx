import { useCallback, useEffect, useState } from 'react'
import { Loader2 } from 'lucide-react'
import { api, ApiError, type PlatformIntegration, type PlatformIntegrationsData, type PlatformIntegrationLog } from '../lib/api'

type Field = { key: string; label: string; options?: [string, string][]; placeholder?: string }
type Spec = { about: string; config: Field[]; secrets: Field[]; webhook?: string }

const SANDBOX: Field = { key: 'sandbox', label: 'Ambiente', options: [['true', 'Sandbox'], ['false', 'Produção']] }

const SPECS: Record<string, Spec> = {
  '99entrega': {
    about: 'A 99 não publica API aberta: o modo real depende do contrato do Portal Empresas. O simulador cobre cotação, corrida, entregador, rastreio e cancelamento.',
    config: [{ key: 'simular_falha', label: 'Simulador: forçar falha', options: [['', 'Não'], ['true', 'Sim']] }],
    secrets: [],
  },
  '99food': {
    about: 'Protocolo da 99Food Open Platform. Cada loja informa o próprio ID de loja no painel dela.',
    config: [{ key: 'app_id', label: 'App ID' }, { key: 'base_url', label: 'URL da API (opcional)', placeholder: 'https://openapi.didi-food.com' }],
    secrets: [{ key: 'app_secret', label: 'App secret' }],
    webhook: '/api/webhooks/99food',
  },
  melhorenvio: {
    about: 'API v2 do Melhor Envio. Exige User-Agent com um contato.',
    config: [SANDBOX, { key: 'user_agent', label: 'User-Agent', placeholder: 'Servitrine (contato@suaempresa.com)' }],
    secrets: [{ key: 'access_token', label: 'Token padrão (lojas podem ter o próprio)' }],
  },
  mercadopago: { about: 'Cobranças das lojas pelo hub de pagamentos. A conta de assinaturas da Servitrine fica em Financeiro.', config: [], secrets: [{ key: 'access_token', label: 'Access token padrão' }] },
  pagseguro: { about: 'PagBank Orders e Checkout.', config: [SANDBOX], secrets: [{ key: 'token', label: 'Token padrão' }], webhook: '/api/webhooks/pagseguro' },
  stripe: { about: 'Stripe Checkout.', config: [], secrets: [{ key: 'secret_key', label: 'Secret key padrão' }, { key: 'webhook_secret', label: 'Webhook signing secret' }], webhook: '/api/webhooks/stripe' },
  whatsapp: {
    about: 'WhatsApp Business Platform (Meta Cloud API). Cada loja pode informar o próprio número.',
    config: [{ key: 'phone_number_id', label: 'Phone number ID padrão' }, { key: 'graph_version', label: 'Versão da Graph API', placeholder: 'v21.0' }],
    secrets: [{ key: 'access_token', label: 'Access token' }, { key: 'app_secret', label: 'App secret (assina o webhook)' }, { key: 'verify_token', label: 'Verify token do webhook' }],
    webhook: '/api/webhooks/whatsapp',
  },
  ia: {
    about: 'Usada no cadastro de produto por foto. "Compatível com OpenAI" aceita modelo local (ex.: Ollama em http://host.docker.internal:11434/v1).',
    config: [
      { key: 'provider', label: 'Provedor', options: [['anthropic', 'Anthropic (Claude)'], ['openai_compatible', 'Compatível com OpenAI / local']] },
      { key: 'model', label: 'Modelo', placeholder: 'claude-sonnet-5-5' },
      { key: 'base_url', label: 'URL base (só compatível/local)' },
    ],
    secrets: [{ key: 'api_key', label: 'Chave de API' }],
  },
}

const message = (e: unknown) => (e instanceof ApiError ? e.message : 'Algo deu errado.')
const engineUrl = ((import.meta.env.VITE_ECOMMERCE_API_URL as string | undefined) || 'http://localhost:4000').replace(/\/$/, '')

function Editor({ item, tenants, onData }: { item: PlatformIntegration; tenants: PlatformIntegrationsData['tenants']; onData: (d: PlatformIntegrationsData) => void }) {
  const spec = SPECS[item.code] ?? { about: '', config: [], secrets: [] }
  const [enabled, setEnabled] = useState(item.enabled)
  const [mode, setMode] = useState(item.mode)
  const [config, setConfig] = useState<Record<string, string>>(item.config)
  const [secrets, setSecrets] = useState<Record<string, string>>({})
  const [busy, setBusy] = useState(false)
  const [feedback, setFeedback] = useState<{ ok: boolean; text: string } | null>(null)

  const run = async (fn: () => Promise<{ ok: boolean; text: string }>) => {
    setBusy(true)
    setFeedback(null)
    try {
      setFeedback(await fn())
    } catch (e) {
      setFeedback({ ok: false, text: message(e) })
    } finally {
      setBusy(false)
    }
  }
  const save = () => run(async () => {
    onData(await api.superadminIntegrationUpdate(item.code, { enabled, mode, config, secrets }))
    setSecrets({})
    return { ok: true, text: 'Configuração salva.' }
  })
  const test = () => run(async () => {
    const out = await api.superadminIntegrationTest(item.code)
    onData(await api.superadminIntegrations())
    return { ok: out.ok, text: out.message }
  })

  return (
    <section className="uf-glass rounded-2xl p-5 space-y-4">
      <div>
        <h2 className="font-bold">{item.name}</h2>
        <p className="text-xs text-uf-silver-dim mt-1">{spec.about}</p>
        {spec.webhook && <p className="text-xs text-uf-silver-dim mt-1">Webhook: <span className="font-mono select-all">{engineUrl}{spec.webhook}</span></p>}
      </div>
      <div className="flex flex-wrap items-center gap-4">
        <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} /> Ativa na plataforma</label>
        <label className="text-sm flex items-center gap-2">Modo
          <select aria-label="Modo" className="input-field !w-auto" value={mode} onChange={(e) => setMode(e.target.value as 'simulado' | 'real')}>
            <option value="simulado">Simulado (local)</option>
            <option value="real">Real</option>
          </select>
        </label>
      </div>
      <div className="grid sm:grid-cols-2 gap-3">
        {spec.config.map((f) => (
          <label key={f.key} className="text-xs text-uf-silver-dim">{f.label}
            {f.options ? (
              <select className="input-field mt-1" value={config[f.key] ?? f.options[0][0]} onChange={(e) => setConfig({ ...config, [f.key]: e.target.value })}>
                {f.options.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
              </select>
            ) : (
              <input className="input-field mt-1" placeholder={f.placeholder} value={config[f.key] ?? ''} onChange={(e) => setConfig({ ...config, [f.key]: e.target.value })} />
            )}
          </label>
        ))}
        {spec.secrets.map((f) => (
          <label key={f.key} className="text-xs text-uf-silver-dim">{f.label}{item.secrets_saved.includes(f.key) && <span className="text-emerald-300"> · salvo</span>}
            <input type="password" autoComplete="new-password" className="input-field mt-1" placeholder={item.secrets_saved.includes(f.key) ? 'deixe vazio para manter' : ''}
              value={secrets[f.key] ?? ''} onChange={(e) => setSecrets({ ...secrets, [f.key]: e.target.value })} />
          </label>
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        <button className="btn-primary text-sm" disabled={busy} onClick={save}>{busy && <Loader2 className="w-4 h-4 animate-spin" />}Salvar</button>
        <button className="btn-ghost text-sm border border-white/10" disabled={busy} onClick={test}>Testar conexão</button>
      </div>
      {feedback && <p role="status" className={`text-sm ${feedback.ok ? 'text-emerald-300' : 'text-red-400'}`}>{feedback.text}</p>}
      {item.last_checked_at && <p className="text-xs text-uf-silver-dim">Último teste ({new Date(item.last_checked_at).toLocaleString('pt-BR')}): {item.last_status} — {item.last_message}</p>}

      <div>
        <h3 className="font-bold text-sm mb-2">Lojas</h3>
        {tenants.length === 0 && <p className="text-xs text-uf-silver-dim">Nenhuma loja provisionada.</p>}
        <ul className="divide-y divide-white/5">
          {tenants.map((t) => {
            const on = t.integrations[item.code] ?? true
            return (
              <li key={t.id} className="flex items-center justify-between gap-3 py-2 text-sm">
                <span>{t.name} <span className="text-uf-silver-dim">({t.slug})</span></span>
                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={on} disabled={busy} onChange={() => run(async () => {
                    onData(await api.superadminIntegrationTenant(item.code, t.id, !on))
                    return { ok: true, text: `${t.name}: ${on ? 'desativada' : 'ativada'}.` }
                  })} /> habilitada
                </label>
              </li>
            )
          })}
        </ul>
      </div>
    </section>
  )
}

export default function SuperIntegracoes() {
  const [data, setData] = useState<PlatformIntegrationsData | null>(null)
  const [selected, setSelected] = useState('99entrega')
  const [logs, setLogs] = useState<PlatformIntegrationLog[]>([])
  const [error, setError] = useState<string | null>(null)

  const loadLogs = useCallback(() => api.superadminIntegrationLogs(selected).then(setLogs).catch((e) => setError(message(e))), [selected])
  useEffect(() => {
    api.superadminIntegrations().then(setData).catch((e) => setError(message(e)))
  }, [])
  useEffect(() => {
    void loadLogs()
  }, [loadLogs, data])

  const item = data?.integrations.find((i) => i.code === selected)
  return (
    <div className="space-y-4">
      {error && <p role="alert" className="error-msg">{error}</p>}
      {!data && !error && <Loader2 className="w-6 h-6 animate-spin text-uf-silver-dim" />}
      <nav className="flex flex-wrap gap-2">
        {data?.integrations.map((i) => (
          <button key={i.code} onClick={() => setSelected(i.code)} className={`rounded-xl border px-3 py-2 text-sm font-semibold ${selected === i.code ? 'border-white/40 bg-white/10' : 'border-white/10 text-uf-silver-dim'}`}>
            {i.name}
            <span className={`block text-[10px] ${!i.enabled ? 'text-red-300' : i.mode === 'real' ? 'text-emerald-300' : 'text-amber-300'}`}>{!i.enabled ? 'desativada' : i.mode}</span>
          </button>
        ))}
      </nav>
      {item && data && <Editor key={item.code} item={item} tenants={data.tenants} onData={setData} />}
      {item && (
        <section className="uf-glass rounded-2xl p-5">
          <div className="flex justify-between items-center mb-2">
            <h3 className="font-bold text-sm">Histórico de requisições</h3>
            <button className="btn-ghost text-xs" onClick={() => void loadLogs()}>Atualizar</button>
          </div>
          {logs.length === 0 && <p className="text-xs text-uf-silver-dim">Nada registrado.</p>}
          <ul className="space-y-1">
            {logs.map((l) => (
              <li key={l.id} className="text-xs border-t border-white/5 pt-1">
                <details>
                  <summary className="cursor-pointer">
                    {new Date(l.created_at).toLocaleString('pt-BR')} · {l.direction === 'in' ? '←' : '→'} {l.operation} · {l.tenant_slug ?? 'plataforma'} · {l.mode} · <span className={l.ok ? 'text-emerald-300' : 'text-red-300'}>{l.ok ? 'ok' : l.error}</span>
                  </summary>
                  <pre className="overflow-x-auto text-[10px] text-uf-silver-dim mt-1">{JSON.stringify({ request: l.request, response: l.response }, null, 2)}</pre>
                </details>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}

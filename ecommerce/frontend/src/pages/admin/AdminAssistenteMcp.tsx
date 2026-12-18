import { useState } from 'react'
import Card from '../../components/ui/Card'
import { hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Token = { id: string; name: string; authorized_person: string; token_prefix: string; scopes: string[]; revoked_at: string | null; last_used_at: string | null }
type Tokens = { tokens: Token[]; available_scopes: string[]; url: string }
type Audit = { id: string; tool: string; ok: boolean; error: string | null; created_at: string; token_name: string; authorized_person: string }

export default function AdminAssistenteMcp() {
  const tokens = useHub<Tokens>('/api/admin/mcp/tokens')
  const audit = useHub<Audit[]>('/api/admin/mcp/audit')
  const [name, setName] = useState('')
  const [person, setPerson] = useState('')
  const [days, setDays] = useState('90')
  const [scopes, setScopes] = useState<string[]>(['loja:ler', 'pedidos:ler', 'vendas:ler', 'produtos:ler', 'estoque:ler'])
  const [secret, setSecret] = useState<string | null>(null)
  const a = useAction()
  const create = () => a.run('create', async () => {
    const out = await hub<{ token: string }>('/api/admin/mcp/tokens', { body: { name, authorized_person: person, scopes, expires_in_days: Number(days) } })
    setSecret(out.token)
    setName('')
    await tokens.reload()
  })
  return (
    <Page title="Assistente (MCP)" subtitle="Conecte um assistente compatível com MCP para consultar e operar esta loja. Cada conexão tem permissões, validade e auditoria.">
      <Card className="p-4 space-y-3">
        <div className="grid sm:grid-cols-3 gap-2">
          <label className="text-xs text-son-silver-dim">Nome da conexão<input className="input-field py-2 text-sm mt-1" value={name} onChange={(e) => setName(e.target.value)} /></label>
          <label className="text-xs text-son-silver-dim">Pessoa autorizada<input className="input-field py-2 text-sm mt-1" value={person} onChange={(e) => setPerson(e.target.value)} /></label>
          <label className="text-xs text-son-silver-dim">Validade (dias)<input inputMode="numeric" className="input-field py-2 text-sm mt-1" value={days} onChange={(e) => setDays(e.target.value)} /></label>
        </div>
        <fieldset className="flex flex-wrap gap-3">
          <legend className="label">Permissões (as de escrita sempre pedem confirmação)</legend>
          {tokens.data?.available_scopes.map((s) => (
            <label key={s} className="flex items-center gap-1.5 text-sm"><input type="checkbox" checked={scopes.includes(s)} onChange={(e) => setScopes(e.target.checked ? [...scopes, s] : scopes.filter((x) => x !== s))} />{s}</label>
          ))}
        </fieldset>
        <button className={small} disabled={a.busy !== null} onClick={create}>Criar conexão</button>
        <Notice error={tokens.error ?? a.error} done={a.done} />
        {secret && (
          <div className="text-sm space-y-1 bg-black/30 rounded-xl p-3">
            <p className="font-semibold text-amber-300">Copie agora: o token não será mostrado de novo.</p>
            <p className="font-mono break-all select-all" data-testid="mcp-token">{secret}</p>
            <p>Servidor HTTP: <span className="font-mono select-all">{tokens.data?.url}</span> (cabeçalho Authorization: Bearer)</p>
            <p>Clientes stdio: <span className="font-mono">node mcp/stdio.mjs</span> com SERVITRINE_MCP_TOKEN e SERVITRINE_MCP_URL.</p>
            <button className={small} onClick={() => setSecret(null)}>Já copiei</button>
          </div>
        )}
      </Card>
      <Card className="p-4">
        <Table head={['Conexão', 'Pessoa', 'Permissões', 'Último uso', 'Situação']} empty="Nenhuma conexão."
          rows={(tokens.data?.tokens ?? []).map((t) => [<span key="n">{t.name} <span className="font-mono text-son-silver-dim">{t.token_prefix}…</span></span>, t.authorized_person, t.scopes.join(', '), t.last_used_at ? when(t.last_used_at) : 'nunca',
            t.revoked_at ? <Pill key="s" tone="bad">revogada</Pill> : <button key="s" className={small} onClick={() => a.run(t.id, async () => tokens.setData(await hub(`/api/admin/mcp/tokens/${t.id}`, { method: 'DELETE' })))}>Revogar</button>])} />
      </Card>
      <Card className="p-4 space-y-2">
        <div className="flex justify-between items-center"><h2 className="font-bold">Auditoria</h2><button className={small} onClick={() => void audit.reload()}>Atualizar</button></div>
        <Notice error={audit.error} />
        <Table head={['Quando', 'Conexão', 'Ferramenta', 'Resultado']} empty="Nenhuma chamada ainda."
          rows={(audit.data ?? []).map((l) => [when(l.created_at), `${l.token_name} (${l.authorized_person})`, l.tool, l.ok ? <Pill key="r" tone="ok">ok</Pill> : <span key="r" className="text-red-300">{l.error}</span>])} />
      </Card>
    </Page>
  )
}

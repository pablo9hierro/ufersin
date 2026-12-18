import { useState } from 'react'
import Card from '../../components/ui/Card'
import { brl, hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table, Tabs } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Customer = { whatsapp: string; name: string; orders: number; total_spent: number; average_ticket: number; days_since_last: number; orders_per_month: number; segment: string; high_ticket: boolean; marketing_opt_in: boolean | null }
type Insights = { summary: { customers: number; recurring: number; inactive: number; new: number; high_ticket: number; opted_in: number; revenue: number; average_ticket: number }; customers: Customer[] }
type Campaign = { id: string; name: string; kind: string; audience: string; total_audience: number; sent: number; skipped_no_consent: number; failed: number; created_at: string }

export default function AdminCampanhas() {
  const [tab, setTab] = useState<'clientes' | 'campanhas'>('clientes')
  const insights = useHub<Insights>('/api/admin/crm/insights')
  const campaigns = useHub<Campaign[]>('/api/admin/crm/campaigns')
  const [form, setForm] = useState({ name: '', kind: 'fidelizacao', audience: 'todos', message: 'Oi {nome}! Temos novidade na {loja}.', coupon_code: '' })
  const a = useAction()
  const s = insights.data?.summary
  const consent = (c: Customer) => a.run(c.whatsapp, async () => {
    await hub('/api/admin/crm/consent', { method: 'PUT', body: { whatsapp: c.whatsapp, opt_in: c.marketing_opt_in !== true } })
    await insights.reload()
  })
  return (
    <Page title="Relacionamento" subtitle="Indicadores calculados dos pedidos reais. Campanhas só chegam a quem autorizou (LGPD).">
      <Tabs value={tab} onChange={setTab} items={[['clientes', 'Clientes'], ['campanhas', 'Campanhas']]} />
      <Notice error={insights.error ?? campaigns.error ?? a.error} done={a.done} />
      {s && (
        <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
          {([['Clientes', s.customers], ['Recorrentes', s.recurring], ['Inativos (30d+)', s.inactive], ['Novos', s.new], ['Alto ticket', s.high_ticket], ['Com consentimento', s.opted_in], ['Faturamento', brl(s.revenue)], ['Ticket médio', brl(s.average_ticket)]] as const).map(([l, v]) => (
            <Card key={l} className="p-3"><p className="text-xs text-son-silver-dim">{l}</p><p className="text-xl font-black">{v}</p></Card>
          ))}
        </div>
      )}
      {tab === 'clientes' ? (
        <Card className="p-4">
          <Table head={['Cliente', 'WhatsApp', 'Pedidos', 'Total', 'Ticket', 'Última compra', 'Segmento', 'Marketing']} empty="Nenhum cliente com pedido ainda."
            rows={(insights.data?.customers ?? []).map((c) => [c.name, c.whatsapp, `${c.orders} (${c.orders_per_month}/mês)`, brl(c.total_spent), brl(c.average_ticket), `há ${c.days_since_last} dia(s)`,
              <span key="s"><Pill tone={c.segment === 'inativo' ? 'warn' : 'ok'}>{c.segment}</Pill> {c.high_ticket && <Pill>alto ticket</Pill>}</span>,
              <button key="b" className={small} onClick={() => consent(c)}>{c.marketing_opt_in ? 'Autorizado ✓' : 'Registrar autorização'}</button>])} />
        </Card>
      ) : (
        <>
          <Card className="p-4 space-y-2">
            <div className="grid sm:grid-cols-4 gap-2">
              <label className="text-xs text-son-silver-dim">Nome<input className="input-field py-2 text-sm mt-1" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></label>
              <label className="text-xs text-son-silver-dim">Tipo<select className="input-field py-2 text-sm mt-1" value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value })}><option value="fidelizacao">Fidelização</option><option value="recuperacao">Recuperação</option><option value="promocao">Promoção</option></select></label>
              <label className="text-xs text-son-silver-dim">Público<select className="input-field py-2 text-sm mt-1" value={form.audience} onChange={(e) => setForm({ ...form, audience: e.target.value })}><option value="todos">Todos</option><option value="recorrentes">Recorrentes</option><option value="inativos">Inativos</option><option value="novos">Novos</option><option value="alto_ticket">Alto ticket</option></select></label>
              <label className="text-xs text-son-silver-dim">Cupom (opcional)<input className="input-field py-2 text-sm mt-1" value={form.coupon_code} onChange={(e) => setForm({ ...form, coupon_code: e.target.value })} /></label>
            </div>
            <label className="block text-xs text-son-silver-dim">Mensagem ({'{nome}'} e {'{loja}'} são substituídos)<textarea rows={3} className="input-field py-2 text-sm mt-1" value={form.message} onChange={(e) => setForm({ ...form, message: e.target.value })} /></label>
            <button className={small} disabled={a.busy !== null} onClick={() => a.run('send', async () => {
              campaigns.setData(await hub('/api/admin/crm/campaigns', { body: form }))
              return 'Campanha processada.'
            })}>Enviar campanha</button>
          </Card>
          <Card className="p-4">
            <Table head={['Quando', 'Campanha', 'Público', 'Enviadas', 'Sem consentimento', 'Falhas']} empty="Nenhuma campanha."
              rows={(campaigns.data ?? []).map((c) => [when(c.created_at), c.name, `${c.audience} (${c.total_audience})`, c.sent, c.skipped_no_consent, c.failed])} />
          </Card>
        </>
      )}
    </Page>
  )
}

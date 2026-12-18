import { useState } from 'react'
import Card from '../../components/ui/Card'
import { brl, hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table, Tabs } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Product = { id: string; name: string; category: string | null; quantity: number; low_stock_threshold: number | null; origin_type: string; low: boolean; total_out: number }
type Report = { products: Product[]; low_count: number; stock_value: number }
type Movement = { id: string; name: string | null; delta: number; quantity_after: number | null; reason: string; created_at: string }

export default function AdminMovimentos() {
  const [tab, setTab] = useState<'posicao' | 'historico'>('posicao')
  const report = useHub<Report>('/api/admin/stock/report')
  const movements = useHub<Movement[]>('/api/admin/stock/movements')
  const [editing, setEditing] = useState<{ id: string; name: string; quantity: string; reason: string } | null>(null)
  const a = useAction()
  const save = () => a.run('adjust', async () => {
    if (!editing) return
    await hub('/api/admin/stock/adjust', { body: { product_id: editing.id, new_quantity: Number(editing.quantity), reason: editing.reason } })
    setEditing(null)
    await Promise.all([report.reload(), movements.reload()])
    return 'Estoque ajustado.'
  })
  return (
    <Page title="Movimentos de estoque" subtitle="Toda entrada, venda, estorno, importação e ajuste fica registrada.">
      <Tabs value={tab} onChange={(v) => { setTab(v); if (v === 'historico') void movements.reload() }} items={[['posicao', 'Posição e alertas'], ['historico', 'Histórico']]} />
      <Notice error={report.error ?? movements.error ?? a.error} done={a.done} />
      {tab === 'posicao' ? (
        <Card className="p-4 space-y-3">
          <p className="text-sm">{report.data?.low_count ?? 0} produto(s) no mínimo · valor em estoque {brl(report.data?.stock_value ?? 0)}</p>
          {editing && (
            <div className="flex flex-wrap gap-2 items-end">
              <p className="w-full text-sm font-semibold">Ajustar {editing.name}</p>
              <label className="text-xs text-son-silver-dim">Nova quantidade<input inputMode="numeric" className="input-field py-2 text-sm mt-1 w-32" value={editing.quantity} onChange={(e) => setEditing({ ...editing, quantity: e.target.value })} /></label>
              <label className="text-xs text-son-silver-dim">Motivo<input className="input-field py-2 text-sm mt-1 w-64" value={editing.reason} onChange={(e) => setEditing({ ...editing, reason: e.target.value })} placeholder="contagem, perda, avaria..." /></label>
              <button className={small} disabled={a.busy !== null} onClick={save}>Salvar ajuste</button>
              <button className={small} onClick={() => setEditing(null)}>Fechar</button>
            </div>
          )}
          <Table head={['Produto', 'Categoria', 'Estoque', 'Mínimo', 'Saídas', '']} empty="Nenhum produto."
            rows={(report.data?.products ?? []).map((p) => [p.name, p.category ?? '—', <span key="q">{p.quantity} {p.low && <Pill tone="bad">baixo</Pill>}</span>, p.low_stock_threshold ?? '—', p.total_out,
              p.origin_type === 'manual' ? <button key="b" className={small} onClick={() => setEditing({ id: p.id, name: p.name, quantity: String(p.quantity), reason: '' })}>Ajustar</button> : <span key="b" className="text-son-silver-dim">ficha técnica</span>])} />
        </Card>
      ) : (
        <Card className="p-4">
          <Table head={['Quando', 'Item', 'Variação', 'Saldo', 'Motivo']} empty="Sem movimentos."
            rows={(movements.data ?? []).map((m) => [when(m.created_at), m.name ?? '—', <span key="d" className={m.delta < 0 ? 'text-red-300' : 'text-emerald-300'}>{m.delta > 0 ? `+${m.delta}` : m.delta}</span>, m.quantity_after ?? '—', m.reason])} />
        </Card>
      )}
    </Page>
  )
}

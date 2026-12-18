import { useState } from 'react'
import Card from '../../components/ui/Card'
import { brl, hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Printer = { id: string; name: string; sector: string; kind: string; address: string | null; columns: number }
type Order = { id: string; customer_name: string; total: number; status: string; created_at: string }
type Job = { id: string; doc_type: string; status: string; content: string; error?: string | null; created_at?: string }

function printInBrowser(content: string) {
  const w = window.open('', '_blank', 'width=420,height=600')
  if (!w) return
  const pre = w.document.createElement('pre')
  pre.style.cssText = 'font:12px monospace;width:72mm;margin:0'
  pre.textContent = content
  w.document.body.appendChild(pre)
  w.focus()
  w.print()
}

export default function AdminImpressao() {
  const printers = useHub<Printer[]>('/api/admin/printers')
  const orders = useHub<Order[]>('/api/admin/orders')
  const jobs = useHub<Job[]>('/api/admin/print/jobs')
  const [form, setForm] = useState({ name: '', sector: 'cozinha', kind: 'local', address: '', columns: '48' })
  const [preview, setPreview] = useState<Job | null>(null)
  const a = useAction()
  const print = (orderId: string, docType: string) => a.run(orderId + docType, async () => {
    const job = await hub<Job>('/api/admin/print', { body: { order_id: orderId, doc_type: docType } })
    setPreview(job)
    await jobs.reload()
    if (job.status === 'falhou') throw new Error(job.error ?? 'Falha ao imprimir.')
    return job.status === 'impresso' ? 'Enviado à impressora.' : 'Documento gerado (pré-visualização).'
  })
  return (
    <Page title="Impressão térmica" subtitle="Impressoras de rede (porta 9100) recebem ESC/POS direto. Sem impressora, o documento é gerado para conferir e imprimir pelo navegador.">
      <Notice error={printers.error ?? orders.error ?? a.error} done={a.done} />
      <Card className="p-4 space-y-3">
        <h2 className="font-bold">Impressoras</h2>
        <div className="grid sm:grid-cols-5 gap-2">
          <input aria-label="Nome" placeholder="Nome" className="input-field py-2 text-sm" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
          <select aria-label="Setor" className="input-field py-2 text-sm" value={form.sector} onChange={(e) => setForm({ ...form, sector: e.target.value })}><option value="cozinha">Cozinha</option><option value="caixa">Caixa</option><option value="balcao">Balcão</option><option value="geral">Geral</option></select>
          <select aria-label="Conexão" className="input-field py-2 text-sm" value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value })}><option value="local">Pré-visualização local</option><option value="rede">Rede (IP)</option></select>
          <input aria-label="IP" placeholder="192.168.0.50" disabled={form.kind !== 'rede'} className="input-field py-2 text-sm" value={form.address} onChange={(e) => setForm({ ...form, address: e.target.value })} />
          <select aria-label="Largura" className="input-field py-2 text-sm" value={form.columns} onChange={(e) => setForm({ ...form, columns: e.target.value })}><option value="48">80 mm</option><option value="32">58 mm</option></select>
        </div>
        <button className={small} disabled={a.busy !== null} onClick={() => a.run('printer', async () => {
          printers.setData(await hub('/api/admin/printers', { body: { ...form, columns: Number(form.columns), address: form.address || null } }))
          return 'Impressora salva.'
        })}>Adicionar</button>
        <Table head={['Nome', 'Setor', 'Conexão', '']} empty="Nenhuma impressora cadastrada."
          rows={(printers.data ?? []).map((p) => [p.name, p.sector, p.kind === 'rede' ? p.address : 'local', <button key="d" className={small} onClick={() => a.run(p.id, async () => printers.setData(await hub(`/api/admin/printers/${p.id}`, { method: 'DELETE' })))}>Remover</button>])} />
      </Card>
      <Card className="p-4">
        <h2 className="font-bold mb-2">Imprimir pedido</h2>
        <Table head={['Quando', 'Cliente', 'Total', 'Status', 'Documentos']} empty="Nenhum pedido."
          rows={(orders.data ?? []).slice(0, 20).map((o) => [when(o.created_at), o.customer_name, brl(o.total), o.status,
            <div key="d" className="flex flex-wrap gap-1">{([['pedido', 'Pedido'], ['cozinha', 'Cozinha'], ['comprovante', 'Comprovante']] as const).map(([t, l]) => <button key={t} className={small} onClick={() => print(o.id, t)}>{l}</button>)}</div>])} />
      </Card>
      {preview && (
        <Card className="p-4 space-y-2">
          <pre className="bg-white text-black text-xs p-3 rounded-lg overflow-x-auto w-fit max-w-full">{preview.content}</pre>
          <button className={small} onClick={() => printInBrowser(preview.content)}>Imprimir pelo navegador</button>
        </Card>
      )}
      <Card className="p-4">
        <h2 className="font-bold mb-2">Últimas impressões</h2>
        <Table head={['Quando', 'Documento', 'Status', '']} empty="Nada impresso."
          rows={(jobs.data ?? []).slice(0, 10).map((j) => [j.created_at ? when(j.created_at) : '', j.doc_type, <Pill key="s" tone={j.status === 'falhou' ? 'bad' : 'ok'}>{j.status}</Pill>, <button key="v" className={small} onClick={() => setPreview(j)}>Ver</button>])} />
      </Card>
    </Page>
  )
}

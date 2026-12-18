import { useState } from 'react'
import { Link } from 'react-router-dom'
import Card from '../../components/ui/Card'
import { hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table, Tabs } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Preview = { filename: string; source: string; columns: string[]; mapping: Record<string, number>; rows: string[][]; fields: string[] }
type Result = { dry_run: boolean; total: number; created: number; updated: number; skipped: number; errors: number; rows: { line: number; name: string; action: string; error: string | null }[] }
type Batch = { id: string; filename: string; source: string; total: number; created: number; updated: number; skipped: number; created_at: string }

const LABELS: Record<string, string> = { name: 'Nome', price: 'Preço', quantity: 'Quantidade', category: 'Categoria', barcode: 'Código de barras', description: 'Descrição', cost_price: 'Custo' }

function FileImport() {
  const [preview, setPreview] = useState<Preview | null>(null)
  const [mapping, setMapping] = useState<Record<string, number>>({})
  const [onDuplicate, setOnDuplicate] = useState('ignorar')
  const [result, setResult] = useState<Result | null>(null)
  const history = useHub<Batch[]>('/api/admin/imports')
  const a = useAction()

  const upload = (file: File) => a.run('upload', async () => {
    const form = new FormData()
    form.append('file', file)
    const out = await hub<Preview>('/api/admin/imports/preview', { form })
    setPreview(out)
    setMapping(out.mapping)
    setResult(null)
  })
  const commit = (dryRun: boolean) => a.run(dryRun ? 'check' : 'commit', async () => {
    if (!preview) return
    const rows = preview.rows.map((r) => Object.fromEntries(Object.entries(mapping).filter(([, i]) => i >= 0).map(([field, i]) => [field, r[i] ?? ''])))
    const out = await hub<Result>('/api/admin/imports/commit', { body: { rows, on_duplicate: onDuplicate, filename: preview.filename, source: preview.source, dry_run: dryRun } })
    setResult(out)
    if (!dryRun) {
      setPreview(null)
      await history.reload()
      return 'Importação concluída.'
    }
  })

  return (
    <div className="space-y-3">
      <Card className="p-4 space-y-3">
        <label className="label">Arquivo (CSV, TXT, XLSX ou XML de nota do fornecedor)</label>
        <input type="file" aria-label="Arquivo para importar" accept=".csv,.txt,.tsv,.xlsx,.xls,.ods,.xml" onChange={(e) => { const f = e.target.files?.[0]; if (f) void upload(f); e.target.value = '' }} />
        <Notice error={a.error} done={a.done} />
        {preview && (
          <>
            <div className="grid sm:grid-cols-4 gap-2">
              {preview.fields.map((field) => (
                <label key={field} className="text-xs text-son-silver-dim">{LABELS[field] ?? field}
                  <select className="input-field py-2 text-sm mt-1" value={mapping[field] ?? -1} onChange={(e) => { setMapping({ ...mapping, [field]: Number(e.target.value) }); setResult(null) }}>
                    <option value={-1}>— não importar —</option>
                    {preview.columns.map((c, i) => <option key={i} value={i}>{c || `coluna ${i + 1}`}</option>)}
                  </select>
                </label>
              ))}
              <label className="text-xs text-son-silver-dim">Se o produto já existir
                <select className="input-field py-2 text-sm mt-1" value={onDuplicate} onChange={(e) => { setOnDuplicate(e.target.value); setResult(null) }}>
                  <option value="ignorar">Ignorar</option>
                  <option value="atualizar">Atualizar dados</option>
                  <option value="somar_estoque">Somar ao estoque</option>
                </select>
              </label>
            </div>
            <p className="text-xs text-son-silver-dim">{preview.rows.length} linha(s). Primeiras 5:</p>
            <Table head={preview.columns} rows={preview.rows.slice(0, 5)} empty="Sem linhas." />
            <div className="flex gap-2">
              <button className={small} disabled={a.busy !== null || (mapping.name ?? -1) < 0} onClick={() => commit(true)}>Validar</button>
              <button className={small} disabled={a.busy !== null || !result?.dry_run} onClick={() => commit(false)}>Confirmar importação</button>
            </div>
          </>
        )}
      </Card>
      {result && (
        <Card className="p-4 space-y-2">
          <p className="text-sm font-semibold">{result.dry_run ? 'Simulação (nada foi gravado)' : 'Resultado'}: {result.created} novo(s), {result.updated} atualizado(s), {result.skipped} ignorado(s), {result.errors} erro(s)</p>
          <Table head={['Linha', 'Produto', 'Ação', 'Observação']} empty="" rows={result.rows.slice(0, 200).map((r) => [r.line, r.name, <Pill key="a" tone={r.action === 'erro' ? 'bad' : r.action === 'ignorado' ? 'dim' : 'ok'}>{r.action}</Pill>, r.error ?? ''])} />
        </Card>
      )}
      <Card className="p-4">
        <h2 className="font-bold mb-2">Importações anteriores</h2>
        <Notice error={history.error} />
        <Table head={['Quando', 'Arquivo', 'Novos', 'Atualizados', 'Ignorados']} empty="Nenhuma importação." rows={(history.data ?? []).map((b) => [when(b.created_at), b.filename, b.created, b.updated, b.skipped])} />
      </Card>
    </div>
  )
}

type Suggestion = { name: string; description: string; category: string }

function PhotoImport() {
  const [draft, setDraft] = useState<(Suggestion & { price: string; quantity: string }) | null>(null)
  const [simulated, setSimulated] = useState(false)
  const [image, setImage] = useState<File | null>(null)
  const a = useAction()
  const analyze = (file: File) => a.run('ai', async () => {
    const form = new FormData()
    form.append('file', file)
    const out = await hub<{ simulated: boolean; suggestion: Suggestion }>('/api/admin/ai/product-suggestion', { form })
    setImage(file)
    setSimulated(out.simulated)
    setDraft({ ...out.suggestion, price: '', quantity: '0' })
  })
  const save = () => a.run('save', async () => {
    if (!draft || !image) return
    const price = Number(draft.price.replace(',', '.'))
    if (!draft.price || Number.isNaN(price)) throw new Error('Informe o preço antes de salvar.')
    const upload = new FormData()
    upload.append('file', image)
    const { url } = await hub<{ url: string }>('/api/admin/products/upload-image', { form: upload })
    const categories = await hub<{ id: string; name: string }[]>('/api/admin/categories')
    const wanted = draft.category?.trim()
    let category = categories.find((c) => c.name.toLowerCase() === wanted?.toLowerCase())
    if (!category && wanted) category = await hub<{ id: string; name: string }>('/api/admin/categories', { body: { name: wanted } })
    await hub('/api/admin/products', { body: { name: draft.name, description: draft.description, price, quantity: Number(draft.quantity) || 0, image_url: url, category_id: category?.id ?? null } })
    setDraft(null)
    return 'Produto cadastrado.'
  })
  return (
    <Card className="p-4 space-y-3">
      <label className="label">Foto do produto (JPG, PNG ou WebP)</label>
      <input type="file" aria-label="Foto do produto" accept="image/jpeg,image/png,image/webp" capture="environment" onChange={(e) => { const f = e.target.files?.[0]; if (f) void analyze(f); e.target.value = '' }} />
      {draft && (
        <div className="space-y-2">
          {simulated && <p className="text-xs text-amber-300">IA em modo simulado: a imagem não foi analisada, os campos vêm do nome do arquivo.</p>}
          {([['name', 'Nome'], ['category', 'Categoria'], ['price', 'Preço (R$)'], ['quantity', 'Estoque']] as const).map(([k, l]) => (
            <label key={k} className="block text-xs text-son-silver-dim">{l}<input className="input-field py-2 text-sm mt-1" value={draft[k]} onChange={(e) => setDraft({ ...draft, [k]: e.target.value })} /></label>
          ))}
          <label className="block text-xs text-son-silver-dim">Descrição<textarea rows={3} className="input-field py-2 text-sm mt-1" value={draft.description} onChange={(e) => setDraft({ ...draft, description: e.target.value })} /></label>
          <button className={small} disabled={a.busy !== null} onClick={save}>Revisei, salvar produto</button>
        </div>
      )}
      <Notice error={a.error} done={a.done} />
    </Card>
  )
}

export default function AdminImportar() {
  const [tab, setTab] = useState<'arquivo' | 'foto'>('arquivo')
  return (
    <Page title="Cadastro inteligente" subtitle="Importe uma lista inteira ou fotografe o produto. Nada é gravado sem sua confirmação.">
      <Tabs value={tab} onChange={setTab} items={[['arquivo', 'Importar arquivo'], ['foto', 'Cadastrar por foto (IA)']]} />
      <p className="text-xs text-son-silver-dim">Cadastro manual em <Link className="underline" to="/admin/produtos">Produtos</Link>; ficha técnica em <Link className="underline" to="/admin/estoque">Estoque</Link>.</p>
      {tab === 'arquivo' ? <FileImport /> : <PhotoImport />}
    </Page>
  )
}

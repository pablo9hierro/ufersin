import { useState } from 'react'
import Card from '../../components/ui/Card'
import { brl, hub, useAction, useHub, when } from '../../lib/hubApi'
import { Notice, Page, Pill, Table, Tabs } from './hub/ui'

const small = 'btn-secondary text-xs py-1.5 px-3'

type Integration = {
  code: string; name: string; category: string; mode: 'simulado' | 'real'; platform_enabled: boolean; enabled: boolean
  config: Record<string, string>; config_keys: string[]; secret_keys: string[]; secrets_saved: string[]
}

const LABELS: Record<string, string> = {
  app_shop_id: 'ID da loja na 99Food', from_postal_code: 'CEP de origem', sender_name: 'Remetente', sender_phone: 'Telefone do remetente',
  sender_email: 'E-mail do remetente', sender_document: 'CPF/CNPJ do remetente', sender_address: 'Endereço', sender_number: 'Número',
  sender_district: 'Bairro', sender_city: 'Cidade', sender_state: 'UF', phone_number_id: 'Phone number ID (Meta)',
  template_name: 'Template aprovado (opcional)', template_language: 'Idioma do template', access_token: 'Access token', token: 'Token', secret_key: 'Secret key',
}

function ModeBadge({ mode }: { mode: string }) {
  return <Pill tone={mode === 'real' ? 'ok' : 'warn'}>{mode === 'real' ? 'real' : 'simulado'}</Pill>
}

function IntegrationCard({ item, onSaved }: { item: Integration; onSaved: (list: Integration[]) => void }) {
  const [enabled, setEnabled] = useState(item.enabled)
  const [config, setConfig] = useState<Record<string, string>>(item.config)
  const [secrets, setSecrets] = useState<Record<string, string>>({})
  const { busy, error, done, run } = useAction()
  const save = () => run('save', async () => {
    onSaved(await hub<Integration[]>(`/api/admin/integrations/${item.code}`, { method: 'PUT', body: { enabled, config, secrets } }))
    setSecrets({})
    return 'Salvo.'
  })
  return (
    <Card className="p-4 space-y-3">
      <div className="flex items-center justify-between gap-2">
        <h2 className="font-bold">{item.name}</h2>
        <ModeBadge mode={item.mode} />
      </div>
      {!item.platform_enabled ? (
        <p className="text-sm text-son-silver-dim">Desativada pela plataforma.</p>
      ) : (
        <>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} /> Ativa nesta loja
          </label>
          <div className="grid sm:grid-cols-2 gap-2">
            {item.config_keys.map((k) => (
              <label key={k} className="text-xs text-son-silver-dim">
                {LABELS[k] ?? k}
                <input className="input-field py-2 text-sm mt-1" value={config[k] ?? ''} onChange={(e) => setConfig({ ...config, [k]: e.target.value })} />
              </label>
            ))}
            {item.secret_keys.map((k) => (
              <label key={k} className="text-xs text-son-silver-dim">
                {LABELS[k] ?? k} {item.secrets_saved.includes(k) && <Pill tone="ok">salvo</Pill>}
                <input type="password" autoComplete="new-password" className="input-field py-2 text-sm mt-1" placeholder={item.secrets_saved.includes(k) ? 'deixe vazio para manter' : ''}
                  value={secrets[k] ?? ''} onChange={(e) => setSecrets({ ...secrets, [k]: e.target.value })} />
              </label>
            ))}
          </div>
          <button className={small} disabled={busy !== null} onClick={save}>Salvar</button>
        </>
      )}
      <Notice error={error} done={done} />
    </Card>
  )
}

function Connections() {
  const { data, setData, error } = useHub<Integration[]>('/api/admin/integrations')
  const own = data?.filter((i) => i.code !== 'ia' && i.code !== '99entrega')
  const managed = data?.filter((i) => i.code === 'ia' || i.code === '99entrega')
  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <Notice error={error} />
      {own?.map((i) => <IntegrationCard key={i.code} item={i} onSaved={setData} />)}
      {managed?.map((i) => (
        <Card key={i.code} className="p-4 flex items-center justify-between gap-2">
          <div>
            <h2 className="font-bold">{i.name}</h2>
            <p className="text-xs text-son-silver-dim">Configurada pela plataforma{i.code === '99entrega' ? '; escolha o provedor em Entregas terceirizadas' : ''}.</p>
          </div>
          <ModeBadge mode={i.mode} />
        </Card>
      ))}
    </div>
  )
}

type FoodOrder = { id: string; external_order_id: string; status: string; mode: string; created_at: string; customer_name: string | null; total: number | null }

function Food99() {
  const { data, setData, error } = useHub<FoodOrder[]>('/api/admin/99food/orders')
  const a = useAction()
  const act = (id: string, action: string) => a.run(id + action, async () => setData(await hub(`/api/admin/99food/orders/${id}/${action}`, { method: 'POST' })))
  return (
    <Card className="p-4 space-y-3">
      <p className="text-sm text-son-silver-dim">Pedidos recebidos da 99Food entram no Kanban já pagos. Avançar o pedido no Kanban também avisa a 99Food.</p>
      <button className={small} disabled={a.busy !== null} onClick={() => a.run('sim', async () => {
        await hub('/api/admin/99food/simulate', { method: 'POST' })
        setData(await hub('/api/admin/99food/orders'))
        return 'Pedido simulado criado.'
      })}>Simular pedido recebido</button>
      <Notice error={error ?? a.error} done={a.done} />
      <Table head={['Pedido', 'Cliente', 'Total', 'Status 99Food', 'Ações']} empty="Nenhum pedido da 99Food ainda."
        rows={(data ?? []).map((o) => [
          <span key="id">{o.external_order_id.slice(-8)} <ModeBadge mode={o.mode} /></span>, o.customer_name ?? '—', brl(o.total ?? 0), o.status,
          <div key="a" className="flex flex-wrap gap-1">
            {o.status === 'novo' && <button className={small} onClick={() => act(o.id, 'confirmar')}>Confirmar</button>}
            {o.status === 'confirmado' && <button className={small} onClick={() => act(o.id, 'pronto')}>Pronto</button>}
            {o.status === 'pronto' && <button className={small} onClick={() => act(o.id, 'entregue')}>Entregue</button>}
            {!['cancelado', 'entregue'].includes(o.status) && <button className={small} onClick={() => act(o.id, 'cancelar')}>Cancelar</button>}
          </div>,
        ])} />
    </Card>
  )
}

type Service = { service_id: string; service_name: string; carrier: string; price: number; delivery_days: number }
type Shipment = { id: string; carrier: string; service_name: string; price: number; status: string; mode: string; tracking_code: string | null; label_url: string | null; recipient: { name?: string; postal_code?: string } }

function Shipping() {
  const { data, setData, error } = useHub<Shipment[]>('/api/admin/shipping/shipments')
  const [cep, setCep] = useState('')
  const [name, setName] = useState('')
  const [address, setAddress] = useState('')
  const [pack, setPack] = useState({ width_cm: '20', height_cm: '10', length_cm: '30', weight_kg: '1' })
  const [services, setServices] = useState<Service[]>([])
  const a = useAction()
  const pkg = () => Object.fromEntries(Object.entries(pack).map(([k, v]) => [k, Number(v.replace(',', '.'))]))
  const act = (id: string, action: string) => a.run(id + action, async () => setData(await hub(`/api/admin/shipping/shipments/${id}/${action}`, { method: 'POST' })))
  return (
    <div className="space-y-3">
      <Card className="p-4 space-y-3">
        <div className="grid sm:grid-cols-4 gap-2">
          <label className="text-xs text-son-silver-dim">CEP de destino<input className="input-field py-2 text-sm mt-1" value={cep} onChange={(e) => setCep(e.target.value)} /></label>
          <label className="text-xs text-son-silver-dim">Destinatário<input className="input-field py-2 text-sm mt-1" value={name} onChange={(e) => setName(e.target.value)} /></label>
          <label className="text-xs text-son-silver-dim sm:col-span-2">Endereço<input className="input-field py-2 text-sm mt-1" value={address} onChange={(e) => setAddress(e.target.value)} /></label>
          {([['width_cm', 'Largura (cm)'], ['height_cm', 'Altura (cm)'], ['length_cm', 'Comprimento (cm)'], ['weight_kg', 'Peso (kg)']] as const).map(([k, l]) => (
            <label key={k} className="text-xs text-son-silver-dim">{l}<input inputMode="decimal" className="input-field py-2 text-sm mt-1" value={pack[k]} onChange={(e) => setPack({ ...pack, [k]: e.target.value })} /></label>
          ))}
        </div>
        <button className={small} disabled={a.busy !== null} onClick={() => a.run('quote', async () => {
          const out = await hub<{ services: Service[] }>('/api/admin/shipping/quote', { body: { to_postal_code: cep, package: pkg() } })
          setServices(out.services)
        })}>Cotar frete</button>
        <Table head={['Transportadora', 'Prazo', 'Valor', '']} empty="Informe o destino e cote."
          rows={services.map((s) => [`${s.carrier} ${s.service_name}`, `${s.delivery_days} dia(s)`, brl(s.price),
            <button key="b" className={small} onClick={() => a.run('create', async () => {
              setData(await hub('/api/admin/shipping/shipments', { body: { service_id: s.service_id, to_postal_code: cep, package: pkg(), recipient: { name, address } } }))
              setServices([])
              return 'Envio adicionado ao carrinho.'
            })}>Escolher</button>])} />
        <Notice error={error ?? a.error} done={a.done} />
      </Card>
      <Card className="p-4">
        <Table head={['Destino', 'Serviço', 'Valor', 'Status', 'Rastreio', 'Ações']} empty="Nenhum envio."
          rows={(data ?? []).map((s) => [`${s.recipient?.name ?? ''} ${s.recipient?.postal_code ?? ''}`, <span key="s">{s.carrier} {s.service_name} <ModeBadge mode={s.mode} /></span>, brl(s.price), s.status, s.tracking_code ?? '—',
            <div key="a" className="flex flex-wrap gap-1">
              {['no_carrinho', 'pago'].includes(s.status) && <button className={small} onClick={() => act(s.id, 'comprar')}>Comprar e gerar etiqueta</button>}
              {s.label_url && <a className={small} href={s.label_url} target="_blank" rel="noreferrer">Etiqueta</a>}
              {['etiqueta_gerada', 'postado', 'em_transito'].includes(s.status) && <button className={small} onClick={() => act(s.id, 'rastrear')}>{s.mode === 'simulado' ? 'Simular rastreio' : 'Atualizar rastreio'}</button>}
              {['no_carrinho', 'pago', 'etiqueta_gerada'].includes(s.status) && <button className={small} onClick={() => act(s.id, 'cancelar')}>Cancelar</button>}
            </div>])} />
      </Card>
    </div>
  )
}

type Payment = { id: string; provider: string; method: string; amount: number; status: string; mode: string; checkout_url: string | null; pix_copia_cola: string | null; error: string | null; created_at: string }

function Payments() {
  const { data, setData, error } = useHub<Payment[]>('/api/admin/payments')
  const [form, setForm] = useState({ provider: 'mercadopago', method: 'pix', order_id: '', amount: '', payer_email: '', payer_document: '' })
  const a = useAction()
  const act = (id: string, action: string, outcome?: string) => a.run(id + action, async () => setData(await hub(`/api/admin/payments/${id}/${action}`, { body: { outcome } })))
  const select = (k: 'provider' | 'method', label: string, options: [string, string][]) => (
    <label className="text-xs text-son-silver-dim">{label}
      <select className="input-field py-2 text-sm mt-1" value={form[k]} onChange={(e) => setForm({ ...form, [k]: e.target.value })}>
        {options.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
      </select>
    </label>
  )
  const input = (k: 'order_id' | 'amount' | 'payer_email' | 'payer_document', label: string) => (
    <label className="text-xs text-son-silver-dim">{label}<input className="input-field py-2 text-sm mt-1" value={form[k]} onChange={(e) => setForm({ ...form, [k]: e.target.value })} /></label>
  )
  return (
    <div className="space-y-3">
      <Card className="p-4 space-y-3">
        <div className="grid sm:grid-cols-3 gap-2">
          {select('provider', 'Provedor', [['mercadopago', 'Mercado Pago'], ['pagseguro', 'PagSeguro'], ['stripe', 'Stripe']])}
          {select('method', 'Forma', [['pix', 'Pix'], ['credito', 'Crédito'], ['debito', 'Débito'], ['link', 'Link de pagamento'], ['pos', 'Maquininha']])}
          {input('order_id', 'ID do pedido (opcional)')}
          {input('amount', 'Valor avulso (R$)')}
          {input('payer_email', 'E-mail do pagador')}
          {input('payer_document', 'CPF/CNPJ do pagador')}
        </div>
        <button className={small} disabled={a.busy !== null} onClick={() => a.run('new', async () => {
          setData(await hub('/api/admin/payments', { body: { provider: form.provider, method: form.method, order_id: form.order_id.trim() || null, amount: form.amount ? Number(form.amount.replace(',', '.')) : null, payer_email: form.payer_email || null, payer_document: form.payer_document || null } }))
          return 'Cobrança criada.'
        })}>Criar cobrança</button>
        <Notice error={error ?? a.error} done={a.done} />
      </Card>
      <Card className="p-4">
        <Table head={['Quando', 'Provedor', 'Valor', 'Status', 'Cobrança', 'Ações']} empty="Nenhuma transação."
          rows={(data ?? []).map((p) => [when(p.created_at), <span key="p">{p.provider} · {p.method} <ModeBadge mode={p.mode} /></span>, brl(p.amount),
            <Pill key="s" tone={p.status === 'aprovado' ? 'ok' : p.status === 'pendente' ? 'warn' : 'bad'}>{p.status}</Pill>,
            p.checkout_url ? <a key="c" className="underline" href={p.checkout_url} target="_blank" rel="noreferrer">abrir link</a> : <span key="c" className="block max-w-40 truncate" title={p.pix_copia_cola ?? p.error ?? ''}>{p.pix_copia_cola ?? p.error ?? '—'}</span>,
            <div key="a" className="flex flex-wrap gap-1">
              {p.status === 'pendente' && p.mode === 'simulado' && <>
                <button className={small} onClick={() => act(p.id, 'simular', 'aprovado')}>Simular aprovado</button>
                <button className={small} onClick={() => act(p.id, 'simular', 'recusado')}>Simular recusado</button>
              </>}
              {p.status === 'pendente' && <button className={small} onClick={() => act(p.id, 'cancelar')}>Cancelar</button>}
              {p.status === 'pendente' && p.mode === 'real' && <button className={small} onClick={() => act(p.id, 'atualizar')}>Consultar</button>}
              {p.status === 'aprovado' && <button className={small} onClick={() => act(p.id, 'estornar')}>Estornar</button>}
            </div>])} />
      </Card>
    </div>
  )
}

type Message = { id: string; direction: string; phone: string; body: string; status: string; mode: string; created_at: string }
type Log = { id: string; code: string; direction: string; operation: string; mode: string; ok: boolean; error: string | null; created_at: string }

function WhatsAppTab() {
  const { data, error, reload } = useHub<Message[]>('/api/admin/whatsapp/messages')
  const [phone, setPhone] = useState('')
  const [message, setMessage] = useState('')
  const a = useAction()
  return (
    <Card className="p-4 space-y-3">
      <div className="grid sm:grid-cols-3 gap-2">
        <input aria-label="Telefone" className="input-field py-2 text-sm" placeholder="Telefone com DDD (55...)" value={phone} onChange={(e) => setPhone(e.target.value)} />
        <input aria-label="Mensagem" className="input-field py-2 text-sm sm:col-span-2" placeholder="Mensagem de teste" value={message} onChange={(e) => setMessage(e.target.value)} />
      </div>
      <button className={small} disabled={a.busy !== null} onClick={() => a.run('send', async () => {
        await hub('/api/admin/whatsapp/test', { body: { phone, message } })
        await reload()
        return 'Mensagem registrada.'
      })}>Enviar teste</button>
      <Notice error={error ?? a.error} done={a.done} />
      <Table head={['Quando', 'Sentido', 'Telefone', 'Mensagem', 'Status']} empty="Nenhuma mensagem."
        rows={(data ?? []).map((m) => [when(m.created_at), m.direction === 'in' ? 'recebida' : 'enviada', m.phone, <span key="b" className="whitespace-pre-wrap">{m.body}</span>, <span key="s">{m.status} <ModeBadge mode={m.mode} /></span>])} />
    </Card>
  )
}

function Logs() {
  const { data, error } = useHub<Log[]>('/api/admin/integration-logs')
  return (
    <Card className="p-4">
      <Notice error={error} />
      <Table head={['Quando', 'Integração', 'Operação', 'Modo', 'Resultado']} empty="Sem registros."
        rows={(data ?? []).map((l) => [when(l.created_at), l.code, `${l.direction === 'in' ? '← ' : '→ '}${l.operation}`, <ModeBadge key="m" mode={l.mode} />, l.ok ? <Pill key="r" tone="ok">ok</Pill> : <span key="r" className="text-red-300">{l.error}</span>])} />
    </Card>
  )
}

type Tab = 'conexoes' | '99food' | 'envios' | 'pagamentos' | 'whatsapp' | 'logs'

export default function AdminIntegracoes() {
  const [tab, setTab] = useState<Tab>('conexoes')
  return (
    <Page title="Integrações" subtitle="No modo simulado tudo funciona e fica registrado, sem chamar serviços externos. O modo real é ligado pela plataforma.">
      <Tabs value={tab} onChange={setTab} items={[['conexoes', 'Conexões'], ['99food', '99Food'], ['envios', 'Envios'], ['pagamentos', 'Pagamentos'], ['whatsapp', 'WhatsApp'], ['logs', 'Histórico']]} />
      {tab === 'conexoes' && <Connections />}
      {tab === '99food' && <Food99 />}
      {tab === 'envios' && <Shipping />}
      {tab === 'pagamentos' && <Payments />}
      {tab === 'whatsapp' && <WhatsAppTab />}
      {tab === 'logs' && <Logs />}
    </Page>
  )
}

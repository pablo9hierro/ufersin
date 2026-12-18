import EntregasTerceirizadasCard from '../../components/admin/EntregasTerceirizadasCard'

export default function AdminEntregasTerceirizadas() {
  return (
    <div>
      <h1 className="text-2xl font-black mb-2">Entregas terceirizadas</h1>
      <p className="text-sm text-son-silver-dim mb-6">
        Escolha o provedor (99Entrega ou Uber Direct) e despache pedidos prontos direto da aba Pedidos.
      </p>
      <EntregasTerceirizadasCard className="p-4" />
    </div>
  )
}

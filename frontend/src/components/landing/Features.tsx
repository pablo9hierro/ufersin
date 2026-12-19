import { motion } from 'framer-motion'
import { CmsText } from '../../lib/cms'

const FEATURES = [
  {
    key: 'features.f1',
    title: 'Catálogo de produto e serviço',
    desc: 'Produtos, ficha técnica de insumo e serviços com peça vinculada — o mesmo catálogo, o mesmo estoque.',
  },
  {
    key: 'features.f2',
    title: 'Checkout pronto',
    desc: 'Carrinho, frete e finalização de pedido já configurados — seu cliente compra sem fricção.',
  },
  {
    key: 'features.f3',
    title: 'Pix e Mercado Pago Point',
    desc: 'Cobrança via Pix no checkout ou na maquininha física, direto do painel — sem outro app.',
  },
  {
    key: 'features.f7',
    title: 'Nota fiscal automática',
    desc: 'NF-e e NFC-e emitidas sozinhas quando o pagamento cai. Sem digitar nada na mão.',
  },
  {
    key: 'features.f4',
    title: 'WhatsApp automático',
    desc: 'Notificações de pedido, status de entrega e recuperação de senha — tudo pelo WhatsApp da sua loja.',
  },
  {
    key: 'features.f5',
    title: 'Equipe e motoboys',
    desc: 'Funcionários com acesso próprio e gestão de entregas com motoboys — disponível no plano Management.',
  },
  {
    key: 'features.f9',
    title: 'PDV com comandas',
    desc: 'Venda de balcão e comanda de mesa no mesmo sistema, sincronizado com o estoque.',
  },
  {
    key: 'features.f6',
    title: 'CRM e campanhas',
    desc: 'Segmentação de clientes, cupons e campanhas promocionais — disponível no plano Premium.',
  },
]

export default function Features() {
  return (
    <section id="recursos" className="uf-section">
      <div className="uf-container grid gap-12 lg:grid-cols-[0.8fr_1.2fr] lg:gap-20">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, margin: '-80px' }}
          transition={{ duration: 0.6 }}
          className="lg:sticky lg:top-32 lg:self-start"
        >
          <h2 className="uf-display text-4xl sm:text-5xl">
            <CmsText contentKey="features.title">Tudo que sua loja precisa, em um só lugar</CmsText>
          </h2>
          <p className="mt-6 max-w-md text-uf-silver-dim">
            <CmsText contentKey="features.sub">
              Nada de juntar cinco ferramentas diferentes. A Servitrine já vem com o que uma loja online
              de verdade precisa pra vender.
            </CmsText>
          </p>
          <a href="#planos" className="btn-primary mt-8 px-7 py-3.5 text-sm">
            Ver planos
          </a>
        </motion.div>

        <ul className="divide-y divide-white/10 border-y border-white/10">
          {FEATURES.map((f) => (
            <motion.li
              key={f.key}
              initial={{ opacity: 0, y: 14 }}
              whileInView={{ opacity: 1, y: 0 }}
              viewport={{ once: true, margin: '-40px' }}
              transition={{ duration: 0.45 }}
              className="group grid gap-1 py-6 sm:grid-cols-[0.9fr_1.1fr] sm:gap-8"
            >
              <h3 className="text-xl font-bold tracking-tight transition-colors group-hover:text-uf-purple">
                <CmsText contentKey={`${f.key}.title`} fallback={f.title} />
              </h3>
              <p className="leading-relaxed text-uf-silver-dim">
                <CmsText contentKey={`${f.key}.desc`} fallback={f.desc} />
              </p>
            </motion.li>
          ))}
        </ul>
      </div>
    </section>
  )
}

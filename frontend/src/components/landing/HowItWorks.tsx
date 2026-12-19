import { motion } from 'framer-motion'
import { CmsText } from '../../lib/cms'

const STEPS = [
  { key: 'howitworks.s1', title: 'Assine', desc: 'Escolha seu plano e crie sua conta em menos de 2 minutos.' },
  { key: 'howitworks.s2', title: 'Pague', desc: 'Pix ou cartão, cobrança recorrente automática todo mês.' },
  { key: 'howitworks.s3', title: 'Configure', desc: 'Nome da loja, categoria, cor, logo e WhatsApp — seu jeito, sua marca.' },
  { key: 'howitworks.s4', title: 'Venda', desc: 'Sua loja já entra no ar com catálogo, checkout e Pix funcionando.' },
]

export default function HowItWorks() {
  return (
    <section id="como-funciona" className="uf-section">
      <div className="uf-container">
        <motion.h2
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, margin: '-80px' }}
          transition={{ duration: 0.6 }}
          className="uf-display max-w-3xl text-4xl sm:text-5xl"
        >
          <CmsText contentKey="howitworks.title">Do zero à primeira venda em minutos</CmsText>
        </motion.h2>

        <ol className="mt-14 grid gap-px overflow-hidden rounded-[1.75rem] border border-white/10 bg-white/10 sm:grid-cols-2 lg:grid-cols-4">
          {STEPS.map((s, i) => (
            <motion.li
              key={s.key}
              initial={{ opacity: 0, y: 16 }}
              whileInView={{ opacity: 1, y: 0 }}
              viewport={{ once: true, margin: '-60px' }}
              transition={{ duration: 0.5, delay: i * 0.08 }}
              className="flex min-h-64 flex-col justify-between bg-uf-black p-7"
            >
              <span className="text-6xl font-extrabold tracking-tighter text-uf-purple" aria-hidden>
                {i + 1}
              </span>
              <div>
                <h3 className="text-xl font-bold tracking-tight">
                  <CmsText contentKey={`${s.key}.title`} fallback={s.title} />
                </h3>
                <p className="mt-2 text-sm leading-relaxed text-uf-silver-dim">
                  <CmsText contentKey={`${s.key}.desc`} fallback={s.desc} />
                </p>
              </div>
            </motion.li>
          ))}
        </ol>
      </div>
    </section>
  )
}

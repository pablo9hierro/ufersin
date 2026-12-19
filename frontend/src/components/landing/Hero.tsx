import { motion } from 'framer-motion'
import { ArrowRight, Bike, PlayCircle, ReceiptText } from 'lucide-react'
import { CmsText } from '../../lib/cms'

const ease = [0.22, 1, 0.36, 1] as const
const rise = {
  hidden: { opacity: 0, y: 28 },
  show: (i: number) => ({ opacity: 1, y: 0, transition: { duration: 0.7, delay: i * 0.09, ease } }),
}

export default function Hero() {
  return (
    <section className="px-3 pt-3 md:px-5 md:pt-5">
      <div className="uf-frame rounded-[2rem] p-2.5 md:p-4">
        <div className="relative overflow-hidden rounded-[1.5rem] bg-uf-black px-6 pb-14 pt-32 md:px-14 md:pb-20 md:pt-40">
          <div className="uf-mesh" aria-hidden>
            <span className="uf-mesh-blob" />
          </div>

          <div className="uf-container grid items-center gap-12 lg:grid-cols-[1.05fr_0.95fr]">
            <div>
              <motion.div variants={rise} initial="hidden" animate="show" custom={0}>
                <CmsText
                  contentKey="landing.hero.headline"
                  as="h1"
                  className="uf-display block text-[2.5rem] sm:text-6xl lg:text-[4rem]"
                />
              </motion.div>

              <motion.div variants={rise} initial="hidden" animate="show" custom={1}>
                <CmsText
                  contentKey="landing.hero.sub"
                  as="p"
                  className="mt-7 block max-w-xl text-base text-uf-silver-dim sm:text-lg"
                />
              </motion.div>

              <motion.div
                variants={rise}
                initial="hidden"
                animate="show"
                custom={2}
                className="mt-10 flex flex-col items-start gap-3 sm:flex-row sm:items-center"
              >
                <a href="#planos" className="btn-primary w-full px-8 py-4 text-base sm:w-auto">
                  Assinar agora
                  <ArrowRight className="h-4 w-4" />
                </a>
                <a href="#demonstracao" className="btn-secondary w-full px-7 py-4 text-base sm:w-auto">
                  <PlayCircle className="h-4 w-4" />
                  Ver demonstração
                </a>
              </motion.div>
            </div>

            <motion.div
              variants={rise}
              initial="hidden"
              animate="show"
              custom={2}
              className="relative mx-auto w-full max-w-xl"
            >
              <div className="rounded-[2rem] bg-white p-3 shadow-[0_30px_60px_-20px_rgba(0,0,0,0.65)] sm:p-5">
                <img
                  src="/logo-servitrine.webp"
                  alt="Servitrine"
                  width={1200}
                  height={800}
                  className="h-auto w-full"
                  fetchPriority="high"
                />
              </div>

              <div
                aria-hidden
                className="uf-float absolute -left-3 bottom-8 flex items-center gap-3 rounded-full border border-white/10 bg-uf-surface/95 py-2.5 pl-2.5 pr-5 shadow-[0_18px_36px_-12px_rgba(0,0,0,0.7)] sm:-left-8"
              >
                <span className="grid h-9 w-9 place-items-center rounded-full bg-uf-purple text-[#1a0d00]">
                  <ReceiptText className="h-4 w-4" />
                </span>
                <span className="leading-tight">
                  <span className="block text-sm font-semibold">Novo pedido</span>
                  <span className="block text-xs text-uf-silver-dim">Pago via Pix</span>
                </span>
              </div>

              <div
                aria-hidden
                className="uf-float uf-float-b absolute -right-2 top-10 flex items-center gap-3 rounded-full border border-white/10 bg-uf-surface/95 py-2.5 pl-2.5 pr-5 shadow-[0_18px_36px_-12px_rgba(0,0,0,0.7)] sm:-right-6"
              >
                <span className="grid h-9 w-9 place-items-center rounded-full bg-uf-blue text-white">
                  <Bike className="h-4 w-4" />
                </span>
                <span className="leading-tight">
                  <span className="block text-sm font-semibold">Motoboy a caminho</span>
                  <span className="block text-xs text-uf-silver-dim">Chega em 12 min</span>
                </span>
              </div>
            </motion.div>
          </div>
        </div>
      </div>
    </section>
  )
}

import { useState } from 'react'
import { useNavigate } from '../../lib/tenantRouter'
import { ArrowRight, MapPin, Package } from 'lucide-react'
import { useProducts } from '../../hooks/useProducts'
import { currency } from '../components/ProductCard'
import { useStoreStatus } from '../../hooks/useStoreStatus'
import { useTenantConfig } from '../../hooks/useTenantConfig'
import { tenantFullAddress, tenantMapsHref, tenantShareLinks } from '../../lib/tenantConfig'
import { closedStoreMessage, getStoreOpenState } from '../../lib/storeHours'
import { useCustomerAuth } from '../../store/customerAuth'
import Shell from '../components/Shell'
import AuthModal from '../components/AuthModal'
import PromoCarousel from '../components/PromoCarousel'
import StoreHoursToggle from '../../components/landing/StoreHoursToggle'
import ShareButton from '../../components/landing/ShareButton'
import { isEssentialStorefront, isDemoModeActive } from '../../lib/demoMode'

export default function Uiux5Landing() {
  const navigate = useNavigate()
  const customerAuth = useCustomerAuth()
  const { data: storeStatus } = useStoreStatus()
  const tenantConfig = useTenantConfig()
  const [showAuthModal, setShowAuthModal] = useState(false)

  const openState = storeStatus ? getStoreOpenState(storeStatus) : null
  const closed = !!openState && !openState.open
  const closedMsg = storeStatus && closed ? closedStoreMessage(storeStatus) : ''
  const isEletronicos = tenantConfig?.vertical === 'eletronicos'
  const defaultBadge = isEletronicos ? 'Assistência técnica de confiança' : 'Feito na hora, todo dia'
  const defaultHeadline = isEletronicos ? 'Conserto\nrápido' : 'Sua loja\naqui'
  const defaultSub = isEletronicos
    ? 'Reparo e manutenção de celulares e eletrônicos, com peça e garantia. Peça pelo site ou chama a gente no WhatsApp.'
    : 'Essa foto e esse texto são exemplo — troque tudo no seu painel pela cara da sua loja.'
  const badge = tenantConfig?.landing_badge?.trim() || defaultBadge
  const headline = tenantConfig?.landing_headline?.trim() || defaultHeadline
  const sub = tenantConfig?.landing_sub?.trim() || defaultSub
  const headlineLines = headline.split(/\n|\\n/)
  const essential = isEssentialStorefront(tenantConfig?.plano)

  const { data: products } = useProducts()
  const featured = (products ?? []).filter((p) => p.quantity > 0).slice(0, 8)
  const heroImg = tenantConfig?.landing_hero_image_url?.trim()
  const storeName = tenantConfig?.loja_nome?.trim() || 'Loja'

  return (
    <Shell>
      {closed && (
        <div className="u5-label border-b border-white/10 px-4 py-3 text-center" style={{ color: 'var(--u5-white)' }}>
          {closedMsg}
        </div>
      )}

      <div className={closed ? 'grayscale opacity-80' : undefined}>
        {/* Hero em tela cheia: a foto vem de Preferências > Layout. */}
        <section className="u5-grain relative flex min-h-[78vh] items-end overflow-hidden sm:min-h-[86vh]" style={{ background: 'var(--u5-surface)' }}>
          {heroImg && <img src={heroImg} alt="" className="absolute inset-0 h-full w-full object-cover" decoding="async" fetchPriority="high" />}
          <div className="absolute inset-0" style={{ background: 'linear-gradient(180deg, rgba(7,7,7,.35) 0%, rgba(7,7,7,.1) 35%, rgba(7,7,7,.92) 100%)' }} />
          <div className="relative w-full px-4 pb-10 sm:px-8 sm:pb-14">
            <div className="mx-auto max-w-6xl">
              <p data-cms-editable="badge" data-cms-default={defaultBadge} className="u5-label flex items-center gap-2.5" style={{ color: 'var(--u5-white)' }}>
                <span className="u5-dot" /> {storeName} · {badge}
              </p>
              <h1 data-cms-editable="headline" data-cms-default={defaultHeadline} className="u5-display mt-4 text-[17vw] leading-[0.86] sm:text-[9rem]">
                {headlineLines.length > 1 ? (
                  <>
                    {headlineLines[0]}
                    <br />
                    <span className="u5-display-accent">{headlineLines.slice(1).join(' ')}</span>
                  </>
                ) : (
                  headline
                )}
              </h1>
              <div className="mt-6 flex flex-col gap-6 sm:flex-row sm:items-end sm:justify-between">
                <p data-cms-editable="sub" data-cms-default={defaultSub} className="max-w-sm text-[15px] leading-relaxed" style={{ color: 'rgba(241,241,239,.78)' }}>
                  {sub}
                </p>
                <div className="flex flex-wrap items-center gap-3">
                  <button onClick={() => navigate('/catalogo')} className="u5-btn-primary px-6 py-3.5 text-sm">
                    <span data-cms-editable="text:btn-produtos" data-cms-label="Botão — Ver produtos" data-cms-default="Ver produtos">
                      {tenantConfig?.landing_texts?.['btn-produtos']?.trim() || 'Ver produtos'}
                    </span>
                  </button>
                  {tenantConfig?.oferece_servicos && (
                    <button onClick={() => navigate('/servicos')} className="u5-btn-secondary px-6 py-3.5 text-sm">
                      <span data-cms-editable="text:btn-servicos" data-cms-label="Botão — Ver serviços" data-cms-default="Ver serviços">
                        {tenantConfig?.landing_texts?.['btn-servicos']?.trim() || 'Ver serviços'}
                      </span>
                    </button>
                  )}
                  <button onClick={() => (customerAuth.token ? navigate('/consultar') : setShowAuthModal(true))} className="u5-btn-secondary px-6 py-3.5 text-sm">
                    <span data-cms-editable="text:btn-acompanhar" data-cms-label="Botão — Acompanhar entrega" data-cms-default="Acompanhar pedido">
                      {tenantConfig?.landing_texts?.['btn-acompanhar']?.trim() || 'Acompanhar pedido'}
                    </span>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* Faixa de destaques em mono, separada por linhas finas. */}
        <div className="border-b border-white/10">
          <div className="mx-auto grid max-w-6xl grid-cols-1 sm:grid-cols-3">
            {[
              { title: 'Entrega rápida', desc: 'Pronto em até 20 min' },
              { title: 'Pague com Pix', desc: 'Aprovação na hora' },
              { title: 'Sempre fresco', desc: 'Feito na hora do pedido' },
            ].map((d, i) => {
              const h = tenantConfig?.landing_highlights?.[i]
              const title = h?.title?.trim() || d.title
              const desc = h?.desc?.trim() || d.desc
              return (
                <div key={i} className={`flex items-baseline gap-4 px-4 py-5 sm:px-8 ${i > 0 ? 'border-t border-white/10 sm:border-l sm:border-t-0' : ''}`}>
                  <span className="u5-label u5-label-accent">0{i + 1}</span>
                  <div>
                    <p data-cms-editable={`highlight:${i}:title`} data-cms-default={d.title} className="text-sm font-semibold uppercase tracking-wide">{title}</p>
                    <p data-cms-editable={`highlight:${i}:desc`} data-cms-default={d.desc} className="mt-0.5 text-xs u5-dim">{desc}</p>
                  </div>
                </div>
              )
            })}
          </div>
        </div>
        {isDemoModeActive() && (
          <p className="mx-auto max-w-6xl px-4 pt-3 text-xs u5-dim sm:px-8">Foto, textos e destaques são exemplo: troque tudo no painel.</p>
        )}

        {featured.length > 0 && (
          <section className="mx-auto max-w-6xl pt-14">
            <div className="flex items-end justify-between gap-4 px-4 sm:px-8">
              <h2 className="u5-display text-4xl sm:text-6xl">Em destaque</h2>
              <button onClick={() => navigate('/catalogo')} className="u5-label flex shrink-0 items-center gap-1.5 pb-1 hover:text-white">
                Ver tudo <ArrowRight className="h-3.5 w-3.5" />
              </button>
            </div>
            <div className="mt-6 flex snap-x gap-4 overflow-x-auto px-4 pb-2 sm:px-8" style={{ scrollbarWidth: 'none' }}>
              {featured.map((p, i) => (
                <button key={p.id} onClick={() => navigate(`/produto/${p.id}`)} className="group w-[62vw] shrink-0 snap-start text-left sm:w-64">
                  <div className="u5-tile">
                    {p.image_url ? <img src={p.image_url} alt={p.name} loading="lazy" decoding="async" /> : <div className="flex h-full items-center justify-center"><Package className="h-10 w-10 u5-dim" /></div>}
                  </div>
                  <p className="u5-label mt-3">Ref {String(i + 1).padStart(3, '0')}</p>
                  <p className="mt-1 truncate text-sm font-semibold uppercase tracking-wide">{p.name}</p>
                  <p className="u5-price mt-0.5 text-sm">{currency(p.price)}</p>
                </button>
              ))}
            </div>
          </section>
        )}

        {!essential && (
          <div className="mx-auto max-w-6xl pt-12">
            <PromoCarousel />
          </div>
        )}

        <div className="mx-auto max-w-6xl px-4 py-14 sm:px-8">
          <div className="u5-rule mb-6 border-t border-white/10" />
          <div className="flex flex-wrap items-center gap-2.5 text-sm u5-dim">
            {tenantMapsHref(tenantConfig) && (
              <a
                href={tenantMapsHref(tenantConfig)!}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex items-center gap-1.5 border border-white/15 px-3 py-2 transition-colors hover:border-white/40"
              >
                <MapPin className="h-4 w-4 shrink-0" /> {tenantFullAddress(tenantConfig)}
              </a>
            )}
            <StoreHoursToggle hours={storeStatus?.hours} variant="u4" />
            <ShareButton links={tenantShareLinks(tenantConfig)} variant="u4" />
          </div>
        </div>
      </div>

      {showAuthModal && (
        <AuthModal
          onClose={() => setShowAuthModal(false)}
          onSuccess={() => {
            setShowAuthModal(false)
            navigate('/consultar')
          }}
        />
      )}
    </Shell>
  )
}

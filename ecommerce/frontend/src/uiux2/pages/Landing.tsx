import { useState } from 'react'
import { useNavigate } from '../../lib/tenantRouter'
import { BadgeCheck, Bike, MapPin, PackageSearch, QrCode, ShoppingBag, Store, Wrench, ClipboardList } from 'lucide-react'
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

// Os 3 temas de layout hoje (ufersin/burgerbite/burgerhouse) nasceram pra
// food-delivery — sem tema dedicado pro ramo eletrônicos ainda, então o
// copy padrão (usado só quando o lojista não personalizou landing_*) tem
// que pelo menos não falar de comida numa loja de assistência técnica.
const DESTAQUES_ECOMMERCE = [
  { icon: Bike, title: 'Chega em 20 minutos', desc: 'Dentro do raio de entrega da loja' },
  { icon: QrCode, title: 'Pix na hora', desc: 'O pedido entra assim que o pagamento cai' },
  { icon: Store, title: 'Retire no balcão', desc: 'Se preferir, é só avisar no pedido' },
]
const DESTAQUES_ELETRONICOS = [
  { icon: ClipboardList, title: 'Orçamento no mesmo dia', desc: 'Você recebe o diagnóstico antes de aprovar' },
  { icon: BadgeCheck, title: 'Peça com garantia', desc: 'A garantia vai registrada na ordem de serviço' },
  { icon: PackageSearch, title: 'Acompanhe pelo site', desc: 'Veja o status do conserto sem ligar' },
]

export default function Uiux2Landing() {
  const navigate = useNavigate()
  const customerAuth = useCustomerAuth()
  const { data: storeStatus } = useStoreStatus()
  const tenantConfig = useTenantConfig()
  const [showAuthModal, setShowAuthModal] = useState(false)

  const openState = storeStatus ? getStoreOpenState(storeStatus) : null
  const closed = !!openState && !openState.open
  const closedMsg = storeStatus && closed ? closedStoreMessage(storeStatus) : ''
  const isEletronicos = tenantConfig?.vertical === 'eletronicos'
  const defaultBadge = ''
  const defaultHeadline = isEletronicos ? 'Conserto de celular e eletrônicos, com garantia' : 'Essa vitrine já é sua'
  const defaultSub = isEletronicos
    ? 'Trocamos tela, bateria e conector na hora. Abra uma ordem de serviço pelo site ou chame no WhatsApp.'
    : 'Essa foto e esse texto são só exemplo — no seu painel você troca tudo pela cara da sua loja em minutos.'
  const badge = tenantConfig?.landing_badge?.trim() || defaultBadge
  const headline = tenantConfig?.landing_headline?.trim() || defaultHeadline
  const sub = tenantConfig?.landing_sub?.trim() || defaultSub
  const DESTAQUES = isEletronicos ? DESTAQUES_ELETRONICOS : DESTAQUES_ECOMMERCE
  const essential = isEssentialStorefront(tenantConfig?.plano)
  const heroImg = tenantConfig?.landing_hero_image_url?.trim() || ''

  return (
    <Shell>
      {closed && (
        <div className="bg-zinc-700/80 text-zinc-100 text-sm text-center px-4 py-3 font-semibold tracking-wide">
          {closedMsg}
        </div>
      )}
      <div className={closed ? 'grayscale opacity-80' : undefined}>
        {/* Herói: a foto que o lojista sobe em Preferências > Layout ocupa o
            topo todo e o texto fica por cima dela. */}
        <section className="px-3 pt-3 sm:px-6 sm:pt-5">
          <div className="relative flex min-h-[440px] items-end overflow-hidden rounded-[28px] sm:min-h-[520px]">
            {heroImg ? (
              <img src={heroImg} alt="" className="absolute inset-0 h-full w-full object-cover" fetchPriority="high" />
            ) : (
              <div className="u2-hero-fallback absolute inset-0" aria-hidden="true" />
            )}
            <div
              className="absolute inset-0"
              style={{ background: 'linear-gradient(to top, rgba(4,8,18,0.92) 0%, rgba(4,8,18,0.55) 45%, rgba(4,8,18,0.08) 100%)' }}
              aria-hidden="true"
            />
            <div className="relative z-[1] w-full max-w-2xl px-6 pb-8 pt-24 text-left text-white sm:px-10 sm:pb-12">
              {badge && (
                <span
                  data-cms-editable="badge"
                  data-cms-default={defaultBadge}
                  className="mb-4 inline-flex rounded-full bg-white/15 px-3 py-1.5 text-xs font-bold backdrop-blur"
                >
                  {badge}
                </span>
              )}
              <h1
                data-cms-editable="headline"
                data-cms-default={defaultHeadline}
                className="text-[2.4rem] font-extrabold leading-[1.02] tracking-[-0.03em] sm:text-6xl"
                style={{ textWrap: 'balance' }}
              >
                {headline}
              </h1>
              <p data-cms-editable="sub" data-cms-default={defaultSub} className="mt-4 max-w-lg text-base text-white/80 sm:text-lg">
                {sub}
              </p>
              <div className="mt-7 flex flex-col gap-3 sm:flex-row">
                <button onClick={() => navigate('/catalogo')} className="u2-btn-primary flex items-center justify-center gap-2 px-7 py-3.5">
                  <ShoppingBag className="h-4 w-4" />{' '}
                  <span data-cms-editable="text:btn-produtos" data-cms-label="Botão — Ver catálogo" data-cms-default="Ver catálogo">
                    {tenantConfig?.landing_texts?.['btn-produtos']?.trim() || 'Ver catálogo'}
                  </span>
                </button>
                {tenantConfig?.oferece_servicos && (
                  <button
                    onClick={() => navigate('/servicos')}
                    className="flex items-center justify-center gap-2 rounded-full border border-white/30 bg-white/10 px-7 py-3.5 font-semibold backdrop-blur transition-colors hover:bg-white/20"
                  >
                    <Wrench className="h-4 w-4" />{' '}
                    <span data-cms-editable="text:btn-servicos" data-cms-label="Botão — Ver serviços" data-cms-default="Ver serviços">
                      {tenantConfig?.landing_texts?.['btn-servicos']?.trim() || 'Ver serviços'}
                    </span>
                  </button>
                )}
                <button
                  onClick={() => (customerAuth.token ? navigate('/consultar') : setShowAuthModal(true))}
                  className="flex items-center justify-center gap-2 rounded-full border border-white/30 bg-white/10 px-7 py-3.5 font-semibold backdrop-blur transition-colors hover:bg-white/20"
                >
                  <span data-cms-editable="text:btn-acompanhar" data-cms-label="Botão — Acompanhar entrega" data-cms-default="Acompanhar entrega">
                    {tenantConfig?.landing_texts?.['btn-acompanhar']?.trim() || 'Acompanhar entrega'}
                  </span>
                </button>
              </div>
            </div>
          </div>
          {isDemoModeActive() && (
            <p className="mt-2 px-2 text-xs u2-dim">Foto e textos de exemplo — troque em Preferências &gt; Layout no seu painel.</p>
          )}
        </section>

        <div className="mx-auto max-w-5xl px-4 pb-16 pt-6 sm:px-8">
          <ul className="flex flex-wrap gap-2.5">
            {DESTAQUES.map((d, i) => {
              const h = tenantConfig?.landing_highlights?.[i]
              const title = h?.title?.trim() || d.title
              const desc = h?.desc?.trim() || d.desc
              return (
                <li key={i} className={`u2-pill u2-pill-${i % 3} flex w-full items-center gap-3 rounded-[26px] py-2.5 pl-2.5 pr-5 sm:w-auto`}>
                  <span className="u2-pill-dot grid h-9 w-9 shrink-0 place-items-center rounded-full">
                    <d.icon className="h-4 w-4" />
                  </span>
                  <span className="leading-tight">
                    <span data-cms-editable={`highlight:${i}:title`} data-cms-default={d.title} className="block text-sm font-bold">
                      {title}
                    </span>
                    <span data-cms-editable={`highlight:${i}:desc`} data-cms-default={d.desc} className="block text-xs u2-dim">
                      {desc}
                    </span>
                  </span>
                </li>
              )
            })}
          </ul>

          {!essential && (
            <div className="mt-8">
              <PromoCarousel />
            </div>
          )}

          <div className="mt-8 flex flex-col gap-3 text-sm u2-oncanvas-dim">
            {tenantMapsHref(tenantConfig) && (
              <a
                href={tenantMapsHref(tenantConfig)!}
                target="_blank"
                rel="noopener noreferrer"
                className="flex items-center gap-1.5 transition-opacity hover:opacity-80"
              >
                <MapPin className="h-4 w-4 shrink-0" /> {tenantFullAddress(tenantConfig)}
              </a>
            )}
            <StoreHoursToggle hours={storeStatus?.hours} variant="u2" />
            <ShareButton links={tenantShareLinks(tenantConfig)} variant="u2" />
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

import { useState } from 'react'
import { useNavigate } from '../../lib/tenantRouter'
import { MapPin, ShoppingBag, Wrench } from 'lucide-react'
import { useStoreStatus } from '../../hooks/useStoreStatus'
import { useTenantConfig } from '../../hooks/useTenantConfig'
import { tenantFullAddress, tenantMapsHref, tenantShareLinks } from '../../lib/tenantConfig'
import { closedStoreMessage, getStoreOpenState } from '../../lib/storeHours'
import { useCustomerAuth } from '../../store/customerAuth'
import Shell from '../components/Shell'
import AuthModal from '../components/AuthModal'
import PromoCarousel from '../components/PromoCarousel'
import EssentialHeroCard from '../../components/landing/EssentialHeroCard'
import StoreHoursToggle from '../../components/landing/StoreHoursToggle'
import ShareButton from '../../components/landing/ShareButton'
import { isEssentialStorefront, isDemoModeActive } from '../../lib/demoMode'

// Os 3 temas de layout hoje (ufersin/burgerbite/burgerhouse) nasceram pra
// food-delivery — sem tema dedicado pro ramo eletrônicos ainda, então o
// copy padrão (usado só quando o lojista não personalizou landing_*) tem
// que pelo menos não falar de comida numa loja de assistência técnica.
const DESTAQUES_ECOMMERCE = [
  { title: 'Chega em 20 minutos', desc: 'Dentro do raio de entrega da loja' },
  { title: 'Pix na hora', desc: 'O pedido entra assim que o pagamento cai' },
  { title: 'Retire no balcão', desc: 'Se preferir, é só avisar no pedido' },
]
const DESTAQUES_ELETRONICOS = [
  { title: 'Orçamento no mesmo dia', desc: 'Você recebe o diagnóstico antes de aprovar' },
  { title: 'Peça com garantia', desc: 'A garantia vai registrada na ordem de serviço' },
  { title: 'Acompanhe pelo site', desc: 'Veja o status do conserto sem ligar' },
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

  return (
    <Shell>
      {closed && (
        <div className="bg-zinc-700/80 text-zinc-100 text-sm text-center px-4 py-3 font-semibold tracking-wide">
          {closedMsg}
        </div>
      )}
      <div className={closed ? 'grayscale opacity-80' : undefined}>
        {essential ? (
          <EssentialHeroCard imageUrl={tenantConfig?.landing_hero_image_url} variant="u2" alt={badge} />
        ) : (
          <PromoCarousel />
        )}
        <div className="relative overflow-hidden">
          <div className="u2-mesh" aria-hidden="true">
            <span className="u2-mesh-blob u2-mesh-blob-a" />
            <span className="u2-mesh-blob u2-mesh-blob-b" />
            <span className="u2-mesh-blob u2-mesh-blob-c" />
          </div>
          <div className="relative z-[1] px-4 sm:px-8 pt-8 pb-16 text-center max-w-2xl mx-auto">
            {(badge || isDemoModeActive()) && (
              <span
                data-cms-editable="badge"
                data-cms-default={defaultBadge}
                className="u2-badge inline-flex px-3 py-1.5 text-xs font-bold mb-4"
              >
                {badge || 'Selo opcional'}
              </span>
            )}
            <h1
              data-cms-editable="headline"
              data-cms-default={defaultHeadline}
              className="u2-oncanvas text-3xl sm:text-4xl font-black leading-tight mb-3"
            >
              {headline.includes('A gente entrega') ? (
                <>
                  {headline.split('A gente entrega')[0]}
                  <span className="u2-gradient-text">A gente entrega</span>
                  {headline.split('A gente entrega')[1] ?? ''}
                </>
              ) : (
                headline
              )}
            </h1>
            <p data-cms-editable="sub" data-cms-default={defaultSub} className="u2-oncanvas-dim mb-7">
              {sub}
            </p>
            <div className="flex flex-col sm:flex-row gap-3 justify-center mb-10">
              <button onClick={() => navigate('/catalogo')} className="u2-btn-primary px-6 py-3 flex items-center justify-center gap-2">
                <ShoppingBag className="w-4 h-4" />{' '}
                <span data-cms-editable="text:btn-produtos" data-cms-label="Botão — Ver catálogo" data-cms-default="Ver catálogo">
                  {tenantConfig?.landing_texts?.['btn-produtos']?.trim() || 'Ver catálogo'}
                </span>
              </button>
              {tenantConfig?.oferece_servicos && (
                <button onClick={() => navigate('/servicos')} className="u2-btn-secondary px-6 py-3 flex items-center justify-center gap-2">
                  <Wrench className="w-4 h-4" />{' '}
                  <span data-cms-editable="text:btn-servicos" data-cms-label="Botão — Ver serviços" data-cms-default="Ver serviços">
                    {tenantConfig?.landing_texts?.['btn-servicos']?.trim() || 'Ver serviços'}
                  </span>
                </button>
              )}
              <button onClick={() => (customerAuth.token ? navigate('/consultar') : setShowAuthModal(true))} className="u2-btn-secondary px-6 py-3 flex items-center justify-center gap-2">
                <span data-cms-editable="text:btn-acompanhar" data-cms-label="Botão — Acompanhar entrega" data-cms-default="Acompanhar entrega">
                  {tenantConfig?.landing_texts?.['btn-acompanhar']?.trim() || 'Acompanhar entrega'}
                </span>
              </button>
            </div>

            <dl className="grid divide-y divide-white/10 border-y border-white/10 text-left mb-8 sm:grid-cols-3 sm:divide-x sm:divide-y-0">
              {DESTAQUES.map((d, i) => {
                const h = tenantConfig?.landing_highlights?.[i]
                const title = h?.title?.trim() || d.title
                const desc = h?.desc?.trim() || d.desc
                return (
                  <div key={i} className="px-4 py-4">
                    <dt data-cms-editable={`highlight:${i}:title`} data-cms-default={d.title} className="font-bold text-sm">
                      {title}
                    </dt>
                    <dd data-cms-editable={`highlight:${i}:desc`} data-cms-default={d.desc} className="mt-1 text-xs u2-dim">
                      {desc}
                    </dd>
                  </div>
                )
              })}
            </dl>
            {isDemoModeActive() && (
              <p className="text-xs u2-dim mb-6 -mt-4">Esses destaques também são exemplo — troque pelos da sua loja no painel.</p>
            )}

            <div className="flex flex-col gap-3 text-sm u2-oncanvas-dim">
              {tenantMapsHref(tenantConfig) && (
                <a
                  href={tenantMapsHref(tenantConfig)!}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="flex items-center justify-center gap-1.5 hover:opacity-80 transition-opacity"
                >
                  <MapPin className="w-4 h-4 shrink-0" /> {tenantFullAddress(tenantConfig)}
                </a>
              )}
              <StoreHoursToggle hours={storeStatus?.hours} variant="u2" />
              <ShareButton links={tenantShareLinks(tenantConfig)} variant="u2" />
            </div>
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

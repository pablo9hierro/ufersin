import { useEffect, useState } from 'react'
import { Link, useLocation, useNavigate } from '../../lib/tenantRouter'
import { ArrowLeft, Heart, History, LogIn, LogOut, Menu, Package, Search, ShoppingBag, Store, Tag, UserPlus, X } from 'lucide-react'
import { useCart } from '../../store/cart'
import { useCustomerAuth } from '../../store/customerAuth'
import CartFab from '../../components/CartFab'
import AuthModal from './AuthModal'
import { brandName, storefrontAllowsCoupons } from '../../lib/demoMode'
import { useTenantConfig } from '../../hooks/useTenantConfig'
import { persistTenantSlug, resolveTenantSlug } from '../../lib/tenantConfig'

// Layout do estilo Editorial (referência CH Pratas): menu à esquerda, nome da
// loja centralizado e espaçado, busca e sacola à direita. Rodapé em faixa de
// abas mono no celular.
function AccountMenu({ onClose }: { onClose: () => void }) {
  const navigate = useNavigate()
  const auth = useCustomerAuth()
  const tenantConfig = useTenantConfig()
  const couponsEnabled = storefrontAllowsCoupons(tenantConfig?.plano)
  const [authMode, setAuthMode] = useState<'login' | 'register' | null>(null)

  const go = (path: string) => {
    onClose()
    navigate(path)
  }

  return (
    <>
      <div className="fixed inset-0 z-40 bg-black/50" onClick={onClose} aria-hidden="true" />
      <div className="u5-panel fixed bottom-0 left-0 right-0 sm:absolute sm:bottom-auto sm:left-0 sm:top-full sm:mt-2 sm:w-64 z-50 p-2 ">
        {auth.token ? (
          <ul className="divide-y divide-white/5">
            <li>
              <button onClick={() => go('/cliente/favoritos')} className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium">
                <Heart className="w-4 h-4 u5-accent" /> Favoritos
              </button>
            </li>
            {couponsEnabled && (
            <li>
              <button onClick={() => go('/cliente/cupons')} className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium">
                <Tag className="w-4 h-4 u5-accent" /> Cupons
              </button>
            </li>
            )}
            <li>
              <button onClick={() => go('/cliente/historico')} className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium">
                <History className="w-4 h-4 u5-accent" /> Histórico de pedidos
              </button>
            </li>
            <li>
              <button
                onClick={() => {
                  onClose()
                  auth.logout()
                }}
                className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium u5-dim"
              >
                <LogOut className="w-4 h-4" /> Sair
              </button>
            </li>
          </ul>
        ) : (
          <ul className="divide-y divide-white/5">
            <li>
              <button onClick={() => setAuthMode('login')} className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium">
                <LogIn className="w-4 h-4 u5-accent" /> Entrar
              </button>
            </li>
            <li>
              <button onClick={() => setAuthMode('register')} className="w-full flex items-center gap-3 px-3 py-3 text-sm font-medium">
                <UserPlus className="w-4 h-4 u5-accent" /> Criar conta
              </button>
            </li>
          </ul>
        )}
      </div>
      {authMode && (
        <AuthModal
          initialMode={authMode}
          onClose={() => setAuthMode(null)}
          onSuccess={() => {
            setAuthMode(null)
            onClose()
          }}
        />
      )}
    </>
  )
}

const TABS = [
  { key: 'catalogo', href: '/catalogo', label: 'Loja', icon: Store },
  { key: 'checkout', href: '/checkout', label: 'Sacola', icon: ShoppingBag },
  { key: 'consultar', href: '/consultar', label: 'Pedidos', icon: Package },
]

export default function Shell({ children }: { children: React.ReactNode }) {
  const location = useLocation()
  const navigate = useNavigate()
  const auth = useCustomerAuth()
  const tenantConfig = useTenantConfig()
  const cartCount = useCart((s) => s.items.reduce((sum, i) => sum + i.quantity, 0))
  const [menuOpen, setMenuOpen] = useState(false)
  const [authOpen, setAuthOpen] = useState(false)
  const isLanding = location.pathname === '/'
  const name = brandName(tenantConfig?.loja_nome)

  useEffect(() => {
    const slug = resolveTenantSlug()
    if (slug) persistTenantSlug(slug)
  }, [])

  return (
    <div className="u5-page pb-16 sm:pb-0">
      <header className="u5-topbar sticky top-0 z-30">
        <div className="relative mx-auto flex min-h-[3.75rem] max-w-6xl items-center justify-between gap-3 px-3 py-2 sm:px-8">
          <div className="z-10 flex shrink-0 items-center gap-1">
            {!isLanding && (
              <button onClick={() => navigate(-1)} className="u5-icon-btn" aria-label="Voltar">
                <ArrowLeft className="h-4 w-4" />
              </button>
            )}
            <div className="relative">
              <button onClick={() => setMenuOpen((o) => !o)} className="u5-icon-btn" aria-label="Menu da conta" aria-expanded={menuOpen}>
                {menuOpen ? <X className="h-[18px] w-[18px]" /> : <Menu className="h-[18px] w-[18px]" />}
              </button>
              {menuOpen && <AccountMenu onClose={() => setMenuOpen(false)} />}
            </div>
            <nav className="ml-3 hidden items-center gap-5 lg:flex">
              {TABS.map((t) => {
                const active = location.pathname === t.href
                return (
                  <Link key={t.key} to={t.href} className={`u5-tab py-1.5 ${active ? 'is-active' : ''}`}>
                    {t.label}
                  </Link>
                )
              })}
            </nav>
          </div>

          <Link
            to="/"
            className="absolute left-1/2 top-1/2 flex max-w-[46%] -translate-x-1/2 -translate-y-1/2 items-center gap-2.5"
            aria-label="Página inicial"
          >
            {tenantConfig?.logo_url ? <img src={tenantConfig.logo_url} alt="" className="h-7 w-7 shrink-0 object-contain" /> : null}
            <span className="u5-wordmark truncate text-[13px] sm:text-base">{name}</span>
          </Link>

          <div className="z-10 flex shrink-0 items-center gap-1">
            <Link to="/catalogo" className="u5-icon-btn" aria-label="Buscar no catálogo">
              <Search className="h-[18px] w-[18px]" />
            </Link>
            {auth.token ? (
              <Link to="/cliente/favoritos" className="u5-icon-btn max-sm:!hidden" aria-label="Favoritos">
                <Heart className="h-[18px] w-[18px]" />
              </Link>
            ) : (
              <button type="button" onClick={() => setAuthOpen(true)} className="u5-icon-btn max-sm:!hidden" aria-label="Favoritos">
                <Heart className="h-[18px] w-[18px]" />
              </button>
            )}
            <Link to="/checkout" className="u5-icon-btn relative" aria-label={`Sacola, ${cartCount} itens`}>
              <ShoppingBag className="h-[18px] w-[18px]" />
              {cartCount > 0 && (
                <span className="u5-tag absolute right-0.5 top-0.5 flex h-4 min-w-4 items-center justify-center px-1 text-[9px]">{cartCount}</span>
              )}
            </Link>
          </div>
        </div>
      </header>

      <CartFab />

      <div className="mx-auto max-w-6xl">{children}</div>

      <nav className="u5-navstrip sm:hidden fixed bottom-0 left-0 right-0 z-30 flex items-stretch">
        {TABS.map((t) => {
          const active = location.pathname === t.href
          return (
            <Link key={t.key} to={t.href} className={`u5-navstrip-item flex-1 flex flex-col items-center gap-1 py-2.5 text-[10px] ${active ? 'is-active' : ''}`}>
              <span className="relative">
                <t.icon className="w-5 h-5" />
                {t.key === 'checkout' && cartCount > 0 && <span className="absolute -top-1.5 -right-2 u5-tag w-4 h-4 !rounded-full text-[8px] flex items-center justify-center">{cartCount}</span>}
              </span>
              {t.label}
            </Link>
          )
        })}
        <button onClick={() => setMenuOpen((o) => !o)} className={`u5-navstrip-item flex-1 flex flex-col items-center gap-1 py-2.5 text-[10px] ${menuOpen ? 'is-active' : ''}`}>
          <Menu className="w-5 h-5" />
          Conta
        </button>
      </nav>
      {authOpen && <AuthModal initialMode="login" onClose={() => setAuthOpen(false)} onSuccess={() => setAuthOpen(false)} />}
    </div>
  )
}

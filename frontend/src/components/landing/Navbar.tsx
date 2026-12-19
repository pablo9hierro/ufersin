import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { AnimatePresence, motion } from 'framer-motion'
import { Menu, X } from 'lucide-react'
import { useIsAuthenticated } from '../../lib/authStore'

const LINKS = [
  { href: '#recursos', label: 'Recursos' },
  { href: '#integracoes', label: 'Integrações' },
  { href: '#planos', label: 'Planos' },
  { href: '#como-funciona', label: 'Como funciona' },
  { href: '#faq', label: 'FAQ' },
]

export default function Navbar() {
  const [scrolled, setScrolled] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const isAuthenticated = useIsAuthenticated()

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 16)
    onScroll()
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => window.removeEventListener('scroll', onScroll)
  }, [])

  // Trava o scroll do body com o menu mobile aberto, e fecha sozinho se a
  // tela crescer pra desktop enquanto ele tá aberto (ex: girar o celular).
  useEffect(() => {
    document.body.style.overflow = menuOpen ? 'hidden' : ''
    return () => {
      document.body.style.overflow = ''
    }
  }, [menuOpen])

  return (
    <motion.header
      initial={{ y: -24, opacity: 0 }}
      animate={{ y: 0, opacity: 1 }}
      transition={{ duration: 0.5 }}
      className="fixed inset-x-0 top-0 z-50 px-5 pt-8 md:px-10 md:pt-10"
    >
      <nav
        className={`mx-auto flex max-w-6xl items-center justify-between gap-3 rounded-full px-2 py-2 transition-colors duration-300 ${
          scrolled || menuOpen ? 'uf-glass' : 'border border-transparent'
        }`}
      >
        <Link to="/" onClick={() => setMenuOpen(false)} aria-label="Servitrine" className="flex shrink-0 items-center gap-2.5 pl-3">
          <img src="/logo-servitrine-sm.webp" alt="" width={420} height={269} className="uf-logo-mark h-11 w-auto" />
          <span className="hidden text-lg font-extrabold tracking-tight sm:inline">Servitrine</span>
        </Link>

        <div className="hidden items-center gap-1 rounded-full border border-white/10 bg-black/45 p-1 md:flex">
          {LINKS.map((l) => (
            <a
              key={l.href}
              href={l.href}
              className="rounded-full px-4 py-2 text-sm font-medium text-uf-silver-dim transition-colors hover:bg-white/10 hover:text-uf-silver"
            >
              {l.label}
            </a>
          ))}
        </div>

        <div className="flex items-center gap-2">
          {isAuthenticated ? (
            <Link to="/meu-plano" className="btn-secondary px-4 py-2.5 text-sm">
              Meu painel
            </Link>
          ) : (
            <Link to="/login" className="btn-ghost hidden px-3 text-sm sm:inline-flex">
              Entrar
            </Link>
          )}
          <a href="#planos" className="btn-primary whitespace-nowrap px-4 py-2.5 text-xs sm:px-5 sm:text-sm">
            Assinar agora
          </a>
          <button
            onClick={() => setMenuOpen((v) => !v)}
            className="flex h-10 w-10 items-center justify-center rounded-full text-uf-silver-dim md:hidden"
            aria-label={menuOpen ? 'Fechar menu' : 'Abrir menu'}
            aria-expanded={menuOpen}
          >
            {menuOpen ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
          </button>
        </div>
      </nav>

      <AnimatePresence>
        {menuOpen && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.25 }}
            className="uf-glass mx-auto mt-2 max-w-6xl overflow-hidden rounded-3xl md:hidden"
          >
            <div className="flex flex-col gap-1 px-5 py-4">
              {LINKS.map((l) => (
                <a
                  key={l.href}
                  href={l.href}
                  onClick={() => setMenuOpen(false)}
                  className="border-b border-white/5 py-3 text-sm text-uf-silver-dim last:border-b-0 hover:text-uf-silver"
                >
                  {l.label}
                </a>
              ))}
              {!isAuthenticated && (
                <Link to="/login" onClick={() => setMenuOpen(false)} className="py-3 text-sm text-uf-silver-dim hover:text-uf-silver">
                  Entrar
                </Link>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.header>
  )
}

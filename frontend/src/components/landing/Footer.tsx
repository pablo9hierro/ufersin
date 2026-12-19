import { Link } from 'react-router-dom'
import { CmsText, useCms } from '../../lib/cms'

export default function Footer() {
  const cms = useCms()
  const instagram = (cms?.get('contato.instagram') || '').trim().replace(/^@/, '')

  return (
    <footer className="border-t border-white/5 py-10 px-5">
      <div className="uf-container flex flex-col sm:flex-row items-center justify-between gap-4">
        <Link to="/" aria-label="Servitrine" className="flex h-11 items-center rounded-full bg-white px-3">
          <img src="/logo-servitrine-sm.webp" alt="Servitrine" width={300} height={200} className="h-9 w-auto" />
        </Link>
        <p className="text-xs text-uf-silver-dim text-center">
          © {new Date().getFullYear()} Servitrine.{' '}
          <CmsText contentKey="footer.tagline">A plataforma que coloca sua loja online em dias.</CmsText>
        </p>
        <div className="flex items-center gap-5 text-xs text-uf-silver-dim">
          <a href="#planos" className="hover:text-uf-silver transition-colors">
            Planos
          </a>
          <a href="#faq" className="hover:text-uf-silver transition-colors">
            FAQ
          </a>
          {instagram && (
            <a
              href={`https://instagram.com/${instagram}`}
              target="_blank"
              rel="noreferrer"
              className="hover:text-uf-silver transition-colors"
            >
              @{instagram}
            </a>
          )}
          <Link to="/login" className="hover:text-uf-silver transition-colors">
            Entrar
          </Link>
        </div>
      </div>
    </footer>
  )
}

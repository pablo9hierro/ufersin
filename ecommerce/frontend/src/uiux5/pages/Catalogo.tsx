import { useEffect, useMemo, useState } from 'react'
import { Loader2, Package, Search, X } from 'lucide-react'
import { productService } from '../../services/productService'
import { categoryService } from '../../services/categoryService'
import { favoriteService } from '../../services/favoriteService'
import { couponService } from '../../services/couponService'
import type { Category, Product, PromotionalProduct } from '../../types'
import { useCart } from '../../store/cart'
import { useCustomerAuth } from '../../store/customerAuth'
import Shell from '../components/Shell'
import ProductCard from '../components/ProductCard'
import EmptyState from '../components/EmptyState'
import ConfirmDialog from '../components/ConfirmDialog'
import AuthModal from '../components/AuthModal'

type SortBy = 'padrao' | 'menor_preco' | 'maior_preco' | 'mais_vendido' | 'alfabetica'

// Catálogo editorial: título condensado, contagem em mono, abas sublinhadas
// e grade de cartões em retrato com bastante respiro.
export default function Uiux5Catalogo() {
  const [products, setProducts] = useState<Product[]>([])
  const [categories, setCategories] = useState<Category[]>([])
  const [promos, setPromos] = useState<PromotionalProduct[]>([])
  const [salesCounts, setSalesCounts] = useState<{ product_id: string; sold_count: number }[]>([])
  const [categoryFilter, setCategoryFilter] = useState('all')
  const [sortBy, setSortBy] = useState<SortBy>('padrao')
  const [loading, setLoading] = useState(true)
  const [search, setSearch] = useState('')
  const [searchOpen, setSearchOpen] = useState(false)
  const [favoriteIds, setFavoriteIds] = useState<Set<string>>(new Set())
  // Igual em /cliente/favoritos: desmarcar pede confirmação, marcar não --
  // aqui o produto não some da tela ao desmarcar (é o catálogo inteiro).
  const [pendingRemove, setPendingRemove] = useState<Product | null>(null)
  const [showAuthModal, setShowAuthModal] = useState(false)

  const { items, addItem, changeQty } = useCart()
  const customerAuth = useCustomerAuth()

  useEffect(() => {
    Promise.all([productService.list(), categoryService.list(), couponService.listPromotionalProducts().catch(() => []), productService.salesCounts().catch(() => [])])
      .then(([p, c, promoList, counts]) => {
        setProducts(p)
        setCategories(c)
        setPromos(promoList)
        setSalesCounts(counts)
      })
      .finally(() => setLoading(false))
  }, [])

  useEffect(() => {
    if (!customerAuth.token) return
    favoriteService
      .list(customerAuth.token)
      .then((favs) => setFavoriteIds(new Set(favs.map((p) => p.id))))
      .catch(() => {})
  }, [customerAuth.token])

  const toggleFavorite = (productId: string) => {
    if (!customerAuth.token) return
    favoriteService
      .toggle(customerAuth.token, productId)
      .then((isNowFavorite) => {
        setFavoriteIds((prev) => {
          const next = new Set(prev)
          if (isNowFavorite) next.add(productId)
          else next.delete(productId)
          return next
        })
      })
      .catch(() => {})
  }

  // Favoritar exige login; sem sessão abre o modal. Logado: marcar direto,
  // desfavoritar pede confirmação.
  const requestToggleFavorite = (product: Product) => {
    if (!customerAuth.token) {
      setShowAuthModal(true)
      return
    }
    if (favoriteIds.has(product.id)) setPendingRemove(product)
    else toggleFavorite(product.id)
  }

  const confirmRemoveFavorite = () => {
    if (!pendingRemove) return
    const product = pendingRemove
    setPendingRemove(null)
    toggleFavorite(product.id)
  }

  const promoByProduct = useMemo(() => {
    const map = new Map<string, PromotionalProduct>()
    for (const promo of promos) if (!map.has(promo.product_id)) map.set(promo.product_id, promo)
    return map
  }, [promos])

  // Categorias que têm pelo menos 1 produto em promoção -- sinal cruzado
  // na própria aba, mesmo fora da aba "Promoção".
  const categoriesWithPromo = useMemo(() => {
    const set = new Set<string>()
    for (const p of products) if (p.category_id && promoByProduct.has(p.id)) set.add(p.category_id)
    return set
  }, [products, promoByProduct])

  const salesByProduct = useMemo(() => {
    const map = new Map<string, number>()
    for (const s of salesCounts) map.set(s.product_id, s.sold_count)
    return map
  }, [salesCounts])

  const isPromo = categoryFilter === 'promo'

  const filtered = useMemo(() => {
    const base = isPromo ? products.filter((p) => promoByProduct.has(p.id)) : categoryFilter === 'all' ? products : products.filter((p) => p.category_id === categoryFilter)
    const q = search.trim().toLowerCase()
    const searched = q ? base.filter((p) => p.name.toLowerCase().includes(q)) : base
    if (sortBy === 'padrao') return searched
    const arr = [...searched]
    if (sortBy === 'menor_preco') arr.sort((a, b) => a.price - b.price)
    if (sortBy === 'maior_preco') arr.sort((a, b) => b.price - a.price)
    if (sortBy === 'mais_vendido') arr.sort((a, b) => (salesByProduct.get(b.id) ?? 0) - (salesByProduct.get(a.id) ?? 0))
    if (sortBy === 'alfabetica') arr.sort((a, b) => a.name.localeCompare(b.name))
    return arr
  }, [products, categoryFilter, isPromo, promoByProduct, search, sortBy, salesByProduct])

  const hasPromo = promoByProduct.size > 0
  const qtyInCart = (id: string) => items.find((i) => i.productId === id)?.quantity ?? 0

  return (
    <Shell>
      <div className="px-4 pb-14 pt-8 sm:px-8">
        <p className="u5-label">Loja / {isPromo ? 'Promoção' : categoryFilter === 'all' ? 'Todos' : categories.find((c) => c.id === categoryFilter)?.name ?? ''}</p>
        <div className="mb-6 mt-2 flex items-end justify-between gap-4">
          <h1 className="u5-display text-5xl sm:text-7xl">Loja completa</h1>
          {!loading && <span className="u5-label shrink-0 pb-1.5">{String(filtered.length).padStart(2, '0')} peças</span>}
        </div>
        <div className="u5-rule mb-6 flex items-center justify-between gap-2 border-b border-white/10">
          <div className="flex gap-5 overflow-x-auto" style={{ scrollbarWidth: 'none' }}>
            <button onClick={() => setCategoryFilter('all')} className={`u5-tab shrink-0 py-3 ${categoryFilter === 'all' ? 'is-active' : ''}`}>
              Todos
            </button>
            {categories.map((c) => (
              <button key={c.id} onClick={() => setCategoryFilter(c.id)} className={`u5-tab shrink-0 py-3 flex items-center gap-1.5 ${categoryFilter === c.id ? 'is-active' : ''}`}>
                {c.name}
                {categoriesWithPromo.has(c.id) && <span className="w-1.5 h-1.5 rounded-full inline-block" style={{ background: 'var(--u5-orange)' }} aria-hidden="true" />}
              </button>
            ))}
            {hasPromo && (
              <button onClick={() => setCategoryFilter('promo')} className={`u5-tab shrink-0 py-3 ${categoryFilter === 'promo' ? 'is-active' : ''}`}>
                Promoção
              </button>
            )}
          </div>
          <button onClick={() => setSearchOpen((o) => !o)} className="u5-icon-btn shrink-0" aria-label="Buscar">
            {searchOpen ? <X className="w-4 h-4" /> : <Search className="w-4 h-4" />}
          </button>
        </div>

        {searchOpen && (
          <div className="u5-input flex items-center px-3.5 py-2.5 mb-4">
            <Search className="w-4 h-4 u5-dim shrink-0" />
            <input autoFocus value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Buscar na loja..." className="flex-1 bg-transparent outline-none text-sm px-2.5" />
          </div>
        )}

        {!loading && filtered.length > 0 && (
          <div className="flex justify-end mb-3">
            <select value={sortBy} onChange={(e) => setSortBy(e.target.value as typeof sortBy)} className="u5-input text-xs px-3 py-2 outline-none" aria-label="Ordenar produtos">
              <option value="padrao">Ordenar por...</option>
              <option value="menor_preco">Menor preço</option>
              <option value="maior_preco">Maior preço</option>
              <option value="mais_vendido">Mais vendido</option>
              <option value="alfabetica">Alfabética (A-Z)</option>
            </select>
          </div>
        )}

        {loading ? (
          <div className="flex justify-center py-20">
            <Loader2 className="w-6 h-6 animate-spin u5-accent" />
          </div>
        ) : filtered.length === 0 ? (
          <EmptyState icon={Package} message="Nenhum produto encontrado." />
        ) : (
          <div className="grid grid-cols-2 gap-x-4 gap-y-9 sm:grid-cols-3 lg:grid-cols-4">
            {filtered.map((product, i) => (
              <ProductCard
                key={product.id}
                product={product}
                qty={qtyInCart(product.id)}
                isFavorite={favoriteIds.has(product.id)}
                onToggleFavorite={() => requestToggleFavorite(product)}
                onAdd={() => addItem(product)}
                onRemove={() => changeQty(product.id, -1)}
                index={i}
              />
            ))}
          </div>
        )}

        {pendingRemove && (
          <ConfirmDialog
            title="Remover dos favoritos"
            message={`Tem certeza que quer remover "${pendingRemove.name}" dos seus favoritos?`}
            confirmLabel="Remover"
            onConfirm={confirmRemoveFavorite}
            onCancel={() => setPendingRemove(null)}
          />
        )}
        {showAuthModal && (
          <AuthModal initialMode="login" onClose={() => setShowAuthModal(false)} onSuccess={() => setShowAuthModal(false)} />
        )}
      </div>
    </Shell>
  )
}

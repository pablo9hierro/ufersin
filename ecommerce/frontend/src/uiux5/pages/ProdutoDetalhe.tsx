import { useParams } from '../../lib/tenantRouter'
import { Loader2, Minus, Package, Plus, ShoppingBag } from 'lucide-react'
import { useProduct } from '../../hooks/useProducts'
import { useCart } from '../../store/cart'
import { useCartDrawer } from '../../store/cartDrawer'
import Shell from '../components/Shell'
import { currency } from '../components/ProductCard'
import EmptyState from '../components/EmptyState'

// Produto editorial: foto grande em retrato, trilha "LOJA / CATEGORIA / REF"
// em mono, título condensado em caixa alta e barra fixa com o botão de compra.
export default function Uiux5ProdutoDetalhe() {
  const { id } = useParams<{ id: string }>()
  const { data: product, loading } = useProduct(id)
  const { items, addItem, changeQty } = useCart()
  const openDrawer = useCartDrawer((s) => s.openDrawer)

  const qty = items.find((i) => i.productId === id)?.quantity ?? 0

  if (loading) {
    return (
      <Shell>
        <div className="flex justify-center py-24">
          <Loader2 className="h-6 w-6 animate-spin u5-accent" />
        </div>
      </Shell>
    )
  }

  if (!product) {
    return (
      <Shell>
        <div className="px-4 pt-6 sm:px-8">
          <EmptyState icon={Package} message="Produto não encontrado." actionLabel="Voltar à loja" actionHref="/catalogo" />
        </div>
      </Shell>
    )
  }

  const outOfStock = product.quantity <= 0
  const ref = String(product.id).replace(/[^a-z0-9]/gi, '').slice(-5).toUpperCase()

  return (
    <Shell>
      <div className="mx-auto max-w-6xl pb-44 sm:pb-32 lg:grid lg:grid-cols-[1.15fr_1fr] lg:gap-12 lg:px-8 lg:pt-8">
        <div className="relative">
          <div className="u5-grain relative aspect-[4/5] overflow-hidden" style={{ background: 'var(--u5-surface)' }}>
            {product.image_url ? (
              <img src={product.image_url} alt={product.name} className="h-full w-full object-cover" decoding="async" />
            ) : (
              <div className="flex h-full items-center justify-center"><Package className="h-16 w-16 u5-dim" /></div>
            )}
          </div>
        </div>

        <div className="px-4 pt-6 sm:px-8 lg:px-0 lg:pt-2">
          <p className="u5-label">
            Loja{product.category_name ? ` / ${product.category_name}` : ''} / Ref {ref}
          </p>
          <h1 className="u5-display mt-3 text-5xl sm:text-6xl">{product.name}</h1>
          <div className="mt-5 flex items-center justify-between border-y border-white/10 py-4">
            <span className="u5-price text-2xl">{currency(product.price)}</span>
            <span className="u5-label flex items-center gap-2">
              <span className="u5-dot" style={outOfStock ? { background: 'var(--u5-gray)' } : undefined} />
              {outOfStock ? 'Esgotado' : product.quantity <= 5 ? `Últimas ${product.quantity}` : 'Em estoque'}
            </span>
          </div>
          {product.description && <p className="mt-6 max-w-prose text-[15px] leading-relaxed u5-dim">{product.description}</p>}

          {qty > 0 && (
            <div className="mt-8 flex items-center justify-between border border-white/10 px-4 py-3">
              <span className="u5-label">Na sacola</span>
              <div className="flex items-center gap-4">
                <button onClick={() => changeQty(product.id, -1)} aria-label="Diminuir" className="flex h-9 w-9 items-center justify-center border border-white/15">
                  <Minus className="h-4 w-4" />
                </button>
                <span className="u5-price w-6 text-center">{qty}</span>
                <button onClick={() => addItem(product)} disabled={qty >= product.quantity} aria-label="Aumentar" className="flex h-9 w-9 items-center justify-center border border-white/15 disabled:opacity-30">
                  <Plus className="h-4 w-4" />
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="fixed inset-x-0 bottom-[61px] z-30 border-t sm:bottom-0 border-white/10 px-4 py-3 backdrop-blur-md" style={{ background: 'rgba(7,7,7,0.88)' }}>
        <div className="mx-auto flex max-w-6xl items-center gap-3">
          <div className="hidden min-w-0 flex-1 sm:block">
            <p className="u5-label truncate">{product.name}</p>
            <p className="u5-price">{currency(product.price)}</p>
          </div>
          {outOfStock ? (
            <span className="u5-btn-secondary flex-1 py-3.5 text-center text-sm opacity-60 sm:flex-none sm:px-10">Esgotado</span>
          ) : qty > 0 ? (
            <button onClick={openDrawer} className="u5-btn-accent flex flex-1 items-center justify-center gap-2 py-3.5 text-sm sm:flex-none sm:px-10">
              <ShoppingBag className="h-4 w-4" /> Ver sacola ({qty})
            </button>
          ) : (
            <button onClick={() => addItem(product)} className="u5-btn-accent flex flex-1 items-center justify-center gap-2 py-3.5 text-sm sm:flex-none sm:px-10">
              <ShoppingBag className="h-4 w-4" /> Adicionar à sacola
            </button>
          )}
        </div>
      </div>
    </Shell>
  )
}

import { Minus, Package, Plus } from 'lucide-react'
import { Link } from '../../lib/tenantRouter'
import type { Product } from '../../types'
import FavoriteButton from './FavoriteButton'
import { OutOfStockRibbon } from '../../components/ProductDetailModal'

export function currency(v: number) {
  return `R$ ${v.toFixed(2).replace('.', ',')}`
}

// Cartão editorial: foto em retrato com moldura fina, referência em mono,
// nome condensado em caixa alta e preço em mono embaixo da foto. A moldura
// fica na cor da loja quando o produto já está na sacola.
export default function ProductCard({
  product,
  qty,
  isFavorite,
  onToggleFavorite,
  onAdd,
  onRemove,
  index,
}: {
  product: Product
  qty: number
  isFavorite?: boolean
  onToggleFavorite?: () => void
  onAdd: () => void
  onRemove: () => void
  index?: number
}) {
  const outOfStock = product.quantity <= 0
  const ref = typeof index === 'number' ? `REF ${String(index + 1).padStart(3, '0')}` : null
  return (
    <div className={outOfStock ? 'opacity-60 grayscale' : undefined}>
      <div className={`u5-tile ${qty > 0 ? 'in-cart' : ''}`}>
        {outOfStock && <OutOfStockRibbon />}
        <Link to={`/produto/${product.id}`} className="absolute inset-0" onClick={(e) => outOfStock && e.preventDefault()}>
          {product.image_url ? (
            <img src={product.image_url} alt={product.name} className="h-full w-full object-cover" loading="lazy" decoding="async" />
          ) : (
            <div className="flex h-full w-full items-center justify-center">
              <Package className="h-9 w-9 u5-dim" />
            </div>
          )}
        </Link>
        {onToggleFavorite && (
          <div className="absolute right-2 top-2 z-10">
            <FavoriteButton checked={!!isFavorite} onClick={onToggleFavorite} />
          </div>
        )}
        {qty > 0 && <span className="u5-chip absolute left-2 top-2 z-10 px-1.5 py-0.5 text-[10px]">{qty} NA SACOLA</span>}
      </div>

      <div className="pt-3">
        {ref && <p className="u5-label mb-1">{ref}</p>}
        <Link to={`/produto/${product.id}`} onClick={(e) => outOfStock && e.preventDefault()}>
          <p className="u5-display line-clamp-2 text-lg leading-[0.95] sm:text-xl">{product.name}</p>
        </Link>
        <div className="mt-2 flex items-center justify-between gap-2">
          <span className="u5-price text-sm">{currency(product.price)}</span>
          {outOfStock ? (
            <span className="u5-label">Esgotado</span>
          ) : qty > 0 ? (
            <div className="flex items-center border border-white/15">
              <button onClick={onRemove} aria-label="Diminuir" className="grid h-8 w-8 place-items-center hover:text-[var(--u5-orange)]">
                <Minus className="h-3.5 w-3.5" />
              </button>
              <span className="u5-price w-6 text-center text-xs">{qty}</span>
              <button onClick={onAdd} disabled={qty >= product.quantity} aria-label="Aumentar" className="grid h-8 w-8 place-items-center hover:text-[var(--u5-orange)] disabled:opacity-30">
                <Plus className="h-3.5 w-3.5" />
              </button>
            </div>
          ) : (
            <button onClick={onAdd} aria-label={`Adicionar ${product.name}`} className="u5-btn-secondary flex h-8 items-center gap-1.5 px-2.5 text-[10px]">
              <Plus className="h-3 w-3" /> Add
            </button>
          )}
        </div>
      </div>
    </div>
  )
}

import type { ReactNode } from 'react'

export function Page({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-2xl font-black mb-1">{title}</h1>
        <p className="text-sm text-son-silver-dim">{subtitle}</p>
      </div>
      {children}
    </div>
  )
}

export function Tabs<T extends string>({ value, onChange, items }: { value: T; onChange: (v: T) => void; items: [T, string][] }) {
  return (
    <div className="flex flex-wrap gap-2" role="tablist">
      {items.map(([id, label]) => (
        <button
          key={id}
          role="tab"
          aria-selected={value === id}
          onClick={() => onChange(id)}
          className={`text-sm font-semibold px-4 py-2 rounded-xl border transition ${value === id ? 'border-son-pink text-white bg-son-surface-light' : 'border-white/10 text-son-silver-dim'}`}
        >
          {label}
        </button>
      ))}
    </div>
  )
}

export function Notice({ error, done }: { error?: string | null; done?: string | null }) {
  return (
    <>
      {error && <p role="alert" className="error-msg text-sm">{error}</p>}
      {done && <p role="status" className="text-sm text-emerald-400">{done}</p>}
    </>
  )
}

export function Pill({ children, tone = 'dim' }: { children: ReactNode; tone?: 'ok' | 'warn' | 'bad' | 'dim' }) {
  const tones = { ok: 'bg-emerald-500/15 text-emerald-300', warn: 'bg-amber-500/15 text-amber-300', bad: 'bg-red-500/15 text-red-300', dim: 'bg-white/10 text-son-silver-dim' }
  return <span className={`inline-block text-[11px] font-semibold px-2 py-0.5 rounded-full ${tones[tone]}`}>{children}</span>
}

export function Table({ head, rows, empty }: { head: string[]; rows: ReactNode[][]; empty: string }) {
  if (!rows.length) return <p className="text-sm text-son-silver-dim">{empty}</p>
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-sm">
        <thead>
          <tr className="text-left text-son-silver-dim">
            {head.map((h, i) => <th key={i} className="py-2 pr-3 font-semibold whitespace-nowrap">{h}</th>)}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i} className="border-t border-white/10 align-top">
              {r.map((c, j) => <td key={j} className="py-2 pr-3">{c}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

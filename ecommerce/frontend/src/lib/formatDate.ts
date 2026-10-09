/** Formatação de datas pra UI — sempre dia/mês/ano (pt-BR). */

function pad2(n: number): string {
  return String(n).padStart(2, '0')
}

/**
 * Parse de ISO / `YYYY-MM-DD` / datetime-local.
 * Date-only (`YYYY-MM-DD`) vira calendário local (evita virar o dia anterior
 * por causa de UTC midnight).
 */
export function parseDateInput(value: string): Date | null {
  const raw = value.trim()
  if (!raw) return null

  const dateOnly = /^(\d{4})-(\d{2})-(\d{2})$/.exec(raw)
  if (dateOnly) {
    const y = Number(dateOnly[1])
    const m = Number(dateOnly[2])
    const d = Number(dateOnly[3])
    const local = new Date(y, m - 1, d)
    if (Number.isNaN(local.getTime()) || local.getFullYear() !== y || local.getMonth() !== m - 1 || local.getDate() !== d) {
      return null
    }
    return local
  }

  // `YYYY-MM-DDTHH:mm` (datetime-local sem timezone) → local
  const localDt = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(raw)
  if (localDt) {
    const local = new Date(
      Number(localDt[1]),
      Number(localDt[2]) - 1,
      Number(localDt[3]),
      Number(localDt[4]),
      Number(localDt[5]),
      Number(localDt[6] ?? 0),
    )
    return Number.isNaN(local.getTime()) ? null : local
  }

  const d = new Date(raw)
  return Number.isNaN(d.getTime()) ? null : d
}

/** `dd/MM/yyyy` — datas de calendário (nascimento, validade, etc.). */
export function formatDate(value: string | null | undefined, fallback = '—'): string {
  if (value == null || !String(value).trim()) return fallback
  const d = parseDateInput(String(value))
  if (!d) return fallback
  return `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)}/${d.getFullYear()}`
}

/** `dd/MM/yyyy HH:mm` — timestamps (pedido criado, pagamento, histórico). */
export function formatDateTime(value: string | null | undefined, fallback = '—'): string {
  if (value == null || !String(value).trim()) return fallback
  const d = parseDateInput(String(value))
  if (!d) return fallback
  return `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)}/${d.getFullYear()} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`
}

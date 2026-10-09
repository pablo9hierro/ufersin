import { describe, expect, it } from 'vitest'
import { formatDate, formatDateTime, parseDateInput } from '../../../lib/formatDate'

describe('formatDate / formatDateTime', () => {
  it('date-only YYYY-MM-DD → dd/MM/yyyy no fuso local (sem shift UTC)', () => {
    expect(formatDate('2026-08-02')).toBe('02/08/2026')
    expect(formatDate('1996-04-12')).toBe('12/04/1996')
  })

  it('ISO com Z → dd/MM/yyyy HH:mm no fuso local', () => {
    const d = parseDateInput('2026-08-01T15:30:00.000Z')
    expect(d).not.toBeNull()
    const expected = formatDateTime('2026-08-01T15:30:00.000Z')
    expect(expected).toMatch(/^\d{2}\/\d{2}\/\d{4} \d{2}:\d{2}$/)
    expect(expected.startsWith(`${String(d!.getDate()).padStart(2, '0')}/`)).toBe(true)
  })

  it('datetime-local sem Z → hora local literal', () => {
    expect(formatDateTime('2026-08-02T18:45')).toBe('02/08/2026 18:45')
  })

  it('vazio / inválido → fallback', () => {
    expect(formatDate(null)).toBe('—')
    expect(formatDate('')).toBe('—')
    expect(formatDate('not-a-date')).toBe('—')
    expect(formatDateTime(undefined, '')).toBe('')
  })
})

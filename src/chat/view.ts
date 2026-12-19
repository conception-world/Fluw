import type { Row } from './tools'
import { diff } from './tools'
import type { ChatStatus, Todo, Tool } from './types'

export const NEAR_END = 24
export const RESUME_TEXT = 'Continue the plan from where it stopped. Check what is already done before you start.'

export const planLeft = (lead: boolean, status: ChatStatus, todos: Todo[]): number =>
  lead && (status === 'idle' || status === 'error') ? todos.filter((t) => t.status !== 'completed').length : 0

export const planStopped = (left: number) => `Plan stopped with ${left} ${left === 1 ? 'step' : 'steps'} left`
export const RESULT_LIMIT = 4000

export const atEnd = (scrollTop: number, clientHeight: number, scrollHeight: number) =>
  scrollHeight - scrollTop - clientHeight <= NEAR_END

export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  if (s < 60) return `${s}s`
  const m = Math.floor(s / 60)
  return `${m}m ${String(s % 60).padStart(2, '0')}s`
}

export const clip = (text: string) => (text.length > RESULT_LIMIT ? text.slice(0, RESULT_LIMIT) + '…' : text)

export const baseName = (path: string) => path.replace(/\\/g, '/').split('/').pop() || path

const URL_LIKE = /^[a-z][a-z0-9+.-]*:/i
const WINDOWS_ABSOLUTE = /^[a-z]:[\\/]/i
const slashes = (p: string) => p.replace(/\\/g, '/')

export function fileTarget(href: string, files: string[], root: string): string | null {
  let clean: string
  try {
    clean = decodeURI(href)
  } catch {
    return null
  }
  clean = slashes(clean.split(/[?#]/)[0]).replace(/:\d+(:\d+)?$/, '')
  if (!clean || clean.split('/').includes('..')) return null
  const base = slashes(root).replace(/\/$/, '')
  if (WINDOWS_ABSOLUTE.test(clean) || clean.startsWith('/')) {
    return base && clean.toLowerCase().startsWith(base.toLowerCase() + '/') ? clean : null
  }
  if (URL_LIKE.test(clean)) return null
  const rel = clean.replace(/^\.\//, '')
  const known = files.includes(rel)
  if (!known && !/^(\.\/|src\/)/.test(clean)) return null
  return base ? `${base}/${rel}` : rel
}

export const hasDiff = (t: Tool) => !t.error && (diff(t)?.length ?? 0) > 0

export type Block = { kind: 'steps'; rows: Row[] } | { kind: 'row'; row: Row }

export function blocks(rows: Row[]): Block[] {
  const out: Block[] = []
  for (const row of rows) {
    const step = row.kind === 'group' || row.kind === 'thinking' || (row.kind === 'tool' && !hasDiff(row))
    const last = out.at(-1)
    if (!step) out.push({ kind: 'row', row })
    else if (last?.kind === 'steps') last.rows.push(row)
    else out.push({ kind: 'steps', rows: [row] })
  }
  return out
}

export type Turns = { turn: number[]; first: Record<number, number>; count: Record<number, number> }

const weight = (row: Row) => (row.kind === 'group' ? row.tools.length : 1)

export function turns(list: Block[]): Turns {
  const out: Turns = { turn: [], first: {}, count: {} }
  let current = -1
  list.forEach((b, i) => {
    if (b.kind === 'row' && b.row.kind === 'user') current = i
    out.turn.push(current)
    if (b.kind !== 'steps') return
    out.first[current] ??= i
    out.count[current] = (out.count[current] ?? 0) + b.rows.reduce((n, r) => n + weight(r), 0)
  })
  return out
}

export const stepsLabel = (n: number) => `${n} ${n === 1 ? 'step' : 'steps'}`

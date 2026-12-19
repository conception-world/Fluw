import type { Branch, LogEntry } from './ipc'

export const PAGE_SIZE = 50

export type Pages = { items: LogEntry[]; more: boolean }

export const firstPage = (got: LogEntry[], limit: number): Pages => ({ items: got, more: got.length === limit })

export const nextPage = (pages: Pages, got: LogEntry[], limit: number): Pages => ({
  items: [...pages.items, ...got],
  more: got.length === limit,
})

export function filterBranches(list: Branch[], query: string): { branches: Branch[]; create: string | null } {
  const text = query.trim()
  const needle = text.toLowerCase()
  const branches = list
    .filter((b) => b.name.toLowerCase().includes(needle))
    .sort((a, b) => Number(a.remote) - Number(b.remote))
  return { branches, create: text && !list.some((b) => b.name === text) ? text : null }
}

const UNITS: [string, number][] = [
  ['y', 31536000],
  ['mo', 2592000],
  ['w', 604800],
  ['d', 86400],
  ['h', 3600],
  ['m', 60],
]

export function relativeTime(time: number, now: number): string {
  const diff = Math.max(0, now - time)
  const unit = UNITS.find(([, s]) => diff >= s)
  return unit ? `${Math.floor(diff / unit[1])}${unit[0]} ago` : 'just now'
}

export function firstLine(error: unknown): string {
  const line = String(error)
    .split(/\r?\n/)
    .map((l) => l.trim())
    .find(Boolean)
  return line?.replace(/^Error:\s*/, '') || 'Something went wrong'
}

export const syncLabel = (upstream: string | null) => (upstream ? 'Sync' : 'Publish branch')

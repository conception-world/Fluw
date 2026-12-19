import type { ChatMeta, NightItem, NightReport, NightResult } from './types'

export type SectionId = 'night' | 'waiting' | 'ready' | 'tonight'
export type Section = { id: SectionId; label: string; items: ChatMeta[] }

const ORDER: SectionId[] = ['night', 'waiting', 'ready', 'tonight']
const LABELS: Record<Exclude<SectionId, 'tonight'>, string> = { night: 'Last night', waiting: 'Waiting for you', ready: 'Ready to review' }

const key = (path: string) => path.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()

export const queuedFor = (night: NightItem[], project: string, chat: string | null): NightItem[] =>
  night.filter((n) => n.chat === chat && key(n.project) === key(project))

export const nightResults = (report: NightReport | null, project: string): Map<string, NightResult> =>
  new Map((report?.results ?? []).filter((r) => key(r.project) === key(project)).map((r) => [r.chat, r]))

export function inbox(list: ChatMeta[], night: NightItem[], report: NightReport | null, project: string, start = '23:00'): { sections: Section[]; rest: ChatMeta[] } {
  const here = key(project)
  const ran = nightResults(report, project)
  const later = new Set(night.filter((n) => key(n.project) === here).map((n) => n.chat))
  const place = (c: ChatMeta): SectionId | null => {
    if (c.status === 'waiting') return 'waiting'
    if (ran.has(c.id)) return 'night'
    if (later.has(c.id)) return 'tonight'
    if (c.status === 'idle' && c.unread && c.added + c.removed > 0) return 'ready'
    return null
  }
  const placed = new Map<SectionId, ChatMeta[]>()
  const rest: ChatMeta[] = []
  for (const c of list) {
    const id = place(c)
    if (id) placed.set(id, [...(placed.get(id) ?? []), c])
    else rest.push(c)
  }
  const sections = ORDER.filter((id) => placed.has(id)).map((id) => ({ id, label: id === 'tonight' ? `Tonight · ${start}` : LABELS[id], items: placed.get(id)! }))
  return { sections, rest }
}

export type NightNote = { dot: 'unread' | 'waiting' | 'error'; stopped: boolean; line: string }

const clock = (at: number) => {
  const d = new Date(at)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

export function nightNote(r: NightResult, ceiling: number): NightNote {
  switch (r.outcome) {
    case 'done':
      return { dot: 'unread', stopped: false, line: r.summary }
    case 'error':
      return { dot: 'error', stopped: false, line: r.summary }
    case 'ceiling':
      return { dot: 'waiting', stopped: true, line: `Stopped at the ${r.ceiling ?? ceiling}% usage ceiling` }
    case 'time':
      return { dot: 'waiting', stopped: true, line: 'Out of night time' }
    case 'needsYou':
      return { dot: 'waiting', stopped: true, line: `Waiting for you since ${clock(r.at)}` }
  }
}

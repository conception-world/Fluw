import type { Board, Card } from '../formats'
import { mergeList } from '../canvas/merge'
import { stable } from '../canvas/model'
import type { History } from './model'

export type Sync = { dirty: boolean; inflight: boolean; busy: boolean; stale: boolean }

export const idle = (): Sync => ({ dirty: false, inflight: false, busy: false, stale: false })

const quiet = (s: Sync) => !s.busy && !s.dirty && !s.inflight

export function onExternal(s: Sync): { state: Sync; reload: boolean } {
  if (quiet(s)) return { state: s, reload: true }
  return { state: { ...s, stale: true }, reload: false }
}

export function settle(s: Sync): { state: Sync; reload: boolean } {
  if (s.stale && quiet(s)) return { state: { ...s, stale: false }, reload: true }
  return { state: s, reload: false }
}

export const same = (a: Board | null, b: Board | null) => !!a && !!b && JSON.stringify(a) === JSON.stringify(b)

export function reconcile(current: Board | null, loaded: Board, lastWritten: Board | null): { board: Board; changed: boolean } {
  if (same(loaded, lastWritten) || same(loaded, current)) return { board: current ?? loaded, changed: false }
  return { board: loaded, changed: true }
}

export function applyLoad(current: Board | null, loaded: Board, lastWritten: Board | null, history: History): { board: Board | null; lastWritten: Board | null } {
  const r = reconcile(current, loaded, lastWritten)
  if (!r.changed) return { board: null, lastWritten: loaded }
  history.clear()
  return { board: r.board, lastWritten: loaded }
}

const shapes = (b: Board) => b.columns.map(({ id, title, head, tail }) => ({ id, title, head, tail }))
const cards = (b: Board) => b.columns.flatMap((c) => c.cards.map((card): { id: string; column: string; card: Card } => ({ id: card.id, column: c.id, card })))

export function mergeBoard(base: Board, local: Board, disk: Board): Board {
  const placed = mergeList(cards(base), cards(local), cards(disk))
  const columns = mergeList(shapes(base), shapes(local), shapes(disk)).map((c) => ({ ...c, cards: placed.filter((p) => p.column === c.id).map((p) => p.card) }))
  const pick = <K extends keyof Board>(k: K) => (stable(local[k]) !== stable(base[k]) ? local[k] : disk[k])
  return { frontmatter: pick('frontmatter'), settings: pick('settings'), eol: pick('eol'), finalNewline: pick('finalNewline'), columns }
}

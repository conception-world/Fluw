import type { Board, Card, Column } from '../formats'

export const HISTORY_LIMIT = 50

const ALPHABET = 'abcdefghijklmnopqrstuvwxyz0123456789'

export function newId(taken: Set<string>): string {
  for (;;) {
    let id = ''
    for (let i = 0; i < 6; i++) id += ALPHABET[Math.floor(Math.random() * ALPHABET.length)]
    if (!taken.has(id)) return id
  }
}

const usedIds = (board: Board) => new Set(board.columns.flatMap((c) => [c.id, ...c.cards.map((k) => k.id)]))

const clone = (board: Board): Board => JSON.parse(JSON.stringify(board))

export type CardView = { title: string; tags: string[]; links: string[]; images: string[] }

export function view(card: Card): CardView {
  const first = card.text.split('\n')[0]
  const images: string[] = []
  const links: string[] = []
  const stripped = first
    .replace(/!\[\[([^\]]+)\]\]/g, (_, t: string) => {
      images.push(t.split('|')[0].trim())
      return ''
    })
    .replace(/\[\[([^\]]+)\]\]/g, (_, t: string) => {
      links.push(t.split('|')[0].trim())
      return ''
    })
  const tags = card.tags.length ? card.tags : (stripped.match(/(?:^|\s)#([^\s#]+)/g) ?? []).map((t) => t.trim().slice(1))
  const title = stripped.replace(/(^|\s)#[^\s#]+/g, '$1').replace(/\s+/g, ' ').trim()
  return { title, tags, links: card.links.length ? card.links : links, images }
}

export function tagTone(tag: string): 'ui' | 'bug' | 'plain' {
  const t = tag.toLowerCase()
  return t === 'ui' ? 'ui' : t === 'bug' ? 'bug' : 'plain'
}

export function locate(board: Board, id: string): { col: number; index: number } | null {
  for (let col = 0; col < board.columns.length; col++) {
    const index = board.columns[col].cards.findIndex((c) => c.id === id)
    if (index >= 0) return { col, index }
  }
  return null
}

export function moveCard(board: Board, id: string, columnId: string, index: number): Board {
  const from = locate(board, id)
  const to = board.columns.findIndex((c) => c.id === columnId)
  if (!from || to < 0) return board
  if (from.col === to && from.index === Math.max(0, Math.min(index, board.columns[to].cards.length - 1))) return board
  const next = clone(board)
  const [card] = next.columns[from.col].cards.splice(from.index, 1)
  const list = next.columns[to].cards
  list.splice(Math.max(0, Math.min(index, list.length)), 0, card)
  return next
}

export function moveColumn(board: Board, id: string, index: number): Board {
  const from = board.columns.findIndex((c) => c.id === id)
  if (from < 0 || from === Math.max(0, Math.min(index, board.columns.length - 1))) return board
  const next = clone(board)
  const [column] = next.columns.splice(from, 1)
  next.columns.splice(Math.max(0, Math.min(index, next.columns.length)), 0, column)
  return next
}

export function addCard(board: Board, columnId: string, text: string, atTop = false): { board: Board; id: string } {
  const next = clone(board)
  const column = next.columns.find((c) => c.id === columnId)
  const id = newId(usedIds(board))
  if (!column) return { board, id: '' }
  const card: Card = { id, text, done: false, tags: [], links: [], chat: null, byAgent: false, mark: ' ', trail: '' }
  if (atTop) column.cards.unshift(card)
  else column.cards.push(card)
  return { board: next, id }
}

export function updateCard(board: Board, id: string, patch: Partial<Pick<Card, 'text' | 'done' | 'chat'>>): Board {
  const at = locate(board, id)
  if (!at) return board
  const next = clone(board)
  const card = next.columns[at.col].cards[at.index]
  Object.assign(card, patch)
  if (patch.done !== undefined) card.mark = patch.done ? (board.columns[at.col].cards[at.index].mark?.trim() || 'x') : ' '
  if (patch.text !== undefined) {
    const v = view({ ...card, tags: [], links: [] })
    card.tags = v.tags
    card.links = v.links
  }
  return next
}

export function removeCard(board: Board, id: string): Board {
  const at = locate(board, id)
  if (!at) return board
  const next = clone(board)
  next.columns[at.col].cards.splice(at.index, 1)
  return next
}

export function renameColumn(board: Board, id: string, title: string): Board {
  const next = clone(board)
  const column = next.columns.find((c) => c.id === id)
  if (!column) return board
  column.title = title
  return next
}

export function removeColumn(board: Board, id: string): Board {
  const next = clone(board)
  next.columns = next.columns.filter((c) => c.id !== id)
  return next
}

export function indexAt(mids: number[], pointer: number): number {
  let i = 0
  while (i < mids.length && mids[i] < pointer) i++
  return i
}

export class History {
  private past: Board[] = []
  private future: Board[] = []

  clear() {
    this.past = []
    this.future = []
  }

  push(board: Board) {
    this.past.push(board)
    if (this.past.length > HISTORY_LIMIT) this.past.shift()
    this.future = []
  }

  undo(current: Board): Board | null {
    const prev = this.past.pop()
    if (!prev) return null
    this.future.push(current)
    return prev
  }

  redo(current: Board): Board | null {
    const next = this.future.pop()
    if (!next) return null
    this.past.push(current)
    return next
  }
}

export const columnOf = (board: Board, id: string): Column | undefined => board.columns.find((c) => c.id === id)

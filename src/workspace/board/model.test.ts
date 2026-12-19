import { describe, expect, it } from 'vitest'
import type { Board, Card } from '../formats'
import { History, HISTORY_LIMIT, addCard, indexAt, moveCard, moveColumn, removeCard, removeColumn, renameColumn, updateCard, view } from './model'

const card = (id: string, text = id, extra: Partial<Card> = {}): Card => ({ id, text, done: false, tags: [], links: [], chat: null, byAgent: false, mark: ' ', trail: '', ...extra })
const board = (): Board => ({
  frontmatter: '---\nkanban-plugin: board\n---\n',
  settings: '%% kanban:settings\n{}\n%%',
  eol: '\r\n',
  finalNewline: false,
  columns: [
    { id: 'c1', title: 'To do', cards: [card('a'), card('b'), card('c', 'c', { trail: '  ', mark: 'x', done: true })], head: ['h'], tail: ['t'] },
    { id: 'c2', title: 'Doing', cards: [card('d')], head: [], tail: [] },
  ],
})
const ids = (b: Board, col: number) => b.columns[col].cards.map((c) => c.id)

describe('moveCard', () => {
  it('moves across columns and keeps raw fields', () => {
    const next = moveCard(board(), 'c', 'c2', 0)
    expect(ids(next, 0)).toEqual(['a', 'b'])
    expect(ids(next, 1)).toEqual(['c', 'd'])
    expect(next.columns[1].cards[0]).toMatchObject({ trail: '  ', mark: 'x' })
    expect(next.eol).toBe('\r\n')
    expect(next.columns[0].head).toEqual(['h'])
  })
  it('reorders inside a column with the index of the list without the card', () => {
    expect(ids(moveCard(board(), 'a', 'c1', 2), 0)).toEqual(['b', 'c', 'a'])
    expect(ids(moveCard(board(), 'c', 'c1', 0), 0)).toEqual(['c', 'a', 'b'])
  })
  it('does not mutate the original', () => {
    const b = board()
    moveCard(b, 'a', 'c2', 0)
    expect(ids(b, 0)).toEqual(['a', 'b', 'c'])
  })
})

describe('moveColumn', () => {
  it('reorders columns', () => {
    expect(moveColumn(board(), 'c1', 1).columns.map((c) => c.id)).toEqual(['c2', 'c1'])
  })
})

describe('addCard and updateCard', () => {
  it('adds a card with a 6 char id', () => {
    const { board: next, id } = addCard(board(), 'c2', 'New #ui')
    expect(id).toMatch(/^[a-z0-9]{6}$/)
    expect(ids(next, 1)).toEqual(['d', id])
  })
  it('works on a reactive proxy of the board', () => {
    const wrap = <T extends object>(o: T): T =>
      new Proxy(o, { get: (t, k) => { const v = Reflect.get(t, k); return v && typeof v === 'object' ? wrap(v) : v } })
    const { board: next, id } = addCard(wrap(board()), 'c2', 'New')
    expect(ids(next, 1)).toEqual(['d', id])
    expect(ids(removeCard(wrap(next), id), 1)).toEqual(['d'])
  })
  it('refreshes tags and links on text edit', () => {
    const next = updateCard(board(), 'a', { text: 'Shop #ui [[Shop UI]]' })
    expect(next.columns[0].cards[0]).toMatchObject({ tags: ['ui'], links: ['Shop UI'] })
  })
})

describe('view', () => {
  it('splits title, tags, links and images', () => {
    expect(view(card('x', 'Shop #ui [[Shop UI]] ![[mock.png]]'))).toEqual({ title: 'Shop', tags: ['ui'], links: ['Shop UI'], images: ['mock.png'] })
  })
})

describe('indexAt', () => {
  it('counts midpoints above the pointer', () => {
    expect(indexAt([10, 40, 70], 50)).toBe(2)
    expect(indexAt([], 5)).toBe(0)
    expect(indexAt([10, 40], 0)).toBe(0)
  })
})

describe('History', () => {
  it('undoes and redoes', () => {
    const h = new History()
    const a = board()
    const b = moveCard(a, 'a', 'c2', 0)
    h.push(a)
    expect(h.undo(b)).toBe(a)
    expect(h.redo(a)).toBe(b)
    expect(h.redo(b)).toBeNull()
  })
  it('keeps exactly 50 steps', () => {
    const h = new History()
    for (let i = 0; i < 60; i++) h.push(board())
    let undone = 0
    while (h.undo(board())) undone++
    expect(undone).toBe(HISTORY_LIMIT)
  })
  it('a new change clears redo', () => {
    const h = new History()
    const a = board()
    h.push(a)
    h.undo(board())
    h.push(a)
    expect(h.redo(a)).toBeNull()
  })
})

describe('same position drops', () => {
  it('return the same board', () => {
    const b = board()
    expect(moveCard(b, 'b', 'c1', 1)).toBe(b)
    expect(moveCard(b, 'c', 'c1', 5)).toBe(b)
    expect(moveColumn(b, 'c1', 0)).toBe(b)
  })
})

describe('remove and rename', () => {
  it('removes a card', () => expect(ids(removeCard(board(), 'b'), 0)).toEqual(['a', 'c']))
  it('removes a column', () => expect(removeColumn(board(), 'c1').columns.map((c) => c.id)).toEqual(['c2']))
  it('renames a column and keeps its raw lines', () => {
    const next = renameColumn(board(), 'c1', 'Backlog')
    expect(next.columns[0]).toMatchObject({ title: 'Backlog', head: ['h'], tail: ['t'] })
  })
})

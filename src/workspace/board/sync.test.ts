import { describe, expect, it } from 'vitest'
import { CHANGED, saveMerged, type Board } from '../formats'
import { History, addCard, moveCard, removeCard, updateCard } from './model'
import { applyLoad, idle, mergeBoard, onExternal, reconcile, same, settle } from './sync'

const board = (title: string): Board => ({ frontmatter: '', settings: '', eol: '\n', finalNewline: true, columns: [{ id: 'c', title, cards: [], head: [], tail: [] }] })

describe('external event during drag, edit or pending change', () => {
  it.each([{ busy: true }, { dirty: true }])('is remembered and reloaded when it ends: %o', (flag) => {
    const during = onExternal({ ...idle(), ...flag })
    expect(during.reload).toBe(false)
    expect(during.state.stale).toBe(true)
    expect(settle(during.state).reload).toBe(false)
    const ended = settle({ ...during.state, busy: false, dirty: false })
    expect(ended.reload).toBe(true)
    expect(ended.state.stale).toBe(false)
  })
})

describe('own write in flight', () => {
  it('never reads while writing, and an event after the write reloads', () => {
    const during = onExternal({ ...idle(), inflight: true })
    expect(during.reload).toBe(false)
    expect(settle({ ...during.state, inflight: false }).reload).toBe(true)
    expect(onExternal(idle()).reload).toBe(true)
  })
  it('our own data coming back is not a change', () => {
    const mine = board('a')
    expect(reconcile(mine, board('a'), null).changed).toBe(false)
    expect(reconcile(mine, board('a'), null).board).toBe(mine)
  })
})

describe('history after reload', () => {
  const withCard = (): Board => {
    const b = board('a')
    return addCard(b, 'c', 'Shop').board
  }

  it('an external change resets the history', () => {
    const h = new History()
    const mine = board('a')
    h.push(board('old'))
    const r = applyLoad(mine, board('external'), null, h)
    expect(r.board).toEqual(board('external'))
    expect(h.undo(board('external'))).toBeNull()
  })

  it('the echo of a done toggle keeps the history', () => {
    const h = new History()
    const before = withCard()
    const id = before.columns[0].cards[0].id
    const after = updateCard(before, id, { done: true })
    h.push(before)
    const echo = structuredClone(after)
    expect(echo.columns[0].cards[0].mark).toBe('x')
    const r = applyLoad(after, echo, echo, h)
    expect(r.board).toBeNull()
    expect(h.undo(after)).toBe(before)
  })

  it('the echo of a tagged new card keeps the history', () => {
    const h = new History()
    const before = board('a')
    const { board: after, id } = addCard(before, 'c', 'Shop #ui')
    h.push(before)
    const echo = structuredClone(after)
    echo.columns[0].cards.find((c) => c.id === id)!.tags = ['ui']
    const r = applyLoad(after, echo, echo, h)
    expect(r.board).toBeNull()
    expect(h.undo(after)).toBe(before)
  })

  it('a read different from the echo is external', () => {
    const h = new History()
    const mine = withCard()
    h.push(board('a'))
    const r = applyLoad(mine, board('other'), mine, h)
    expect(r.board).toEqual(board('other'))
    expect(h.undo(board('other'))).toBeNull()
  })
})

describe('3-way merge of the board', () => {
  const start = (): Board => {
    let b = board('Todo')
    b = { ...b, columns: [...b.columns, { id: 'd', title: 'Done', cards: [], head: [], tail: [] }] }
    b = addCard(b, 'c', 'one').board
    return addCard(b, 'c', 'two').board
  }

  it('keeps a card the agent added while the user dragged another', () => {
    const base = start()
    const [one, two] = base.columns[0].cards
    const local = moveCard(base, one.id, 'd', 0)
    const disk = addCard(base, 'c', 'from the agent').board
    const out = mergeBoard(base, local, disk)
    expect(out.columns[0].cards.map((c) => c.text)).toEqual(['two', 'from the agent'])
    expect(out.columns[1].cards.map((c) => c.id)).toEqual([one.id])
    expect(out.columns[0].cards[0].id).toBe(two.id)
  })

  it('takes the agent edit on a card the user left alone and keeps the user edit on the same card', () => {
    const base = start()
    const [one, two] = base.columns[0].cards
    const local = updateCard(base, one.id, { text: 'mine' })
    const disk = updateCard(updateCard(base, two.id, { text: 'agent two' }), one.id, { text: 'agent one' })
    const out = mergeBoard(base, local, disk)
    expect(out.columns[0].cards.map((c) => c.text)).toEqual(['mine', 'agent two'])
  })

  it('drops a card either side deleted', () => {
    const base = start()
    const [one, two] = base.columns[0].cards
    const out = mergeBoard(base, removeCard(base, one.id), removeCard(base, two.id))
    expect(out.columns[0].cards).toEqual([])
  })
})

describe('saving over an agent write the board has not seen yet', () => {
  it('merges and retries instead of overwriting the agent card', async () => {
    const base = addCard(board('Todo'), 'c', 'one').board
    let disk = addCard(base, 'c', 'from the agent').board
    let local = updateCard(base, base.columns[0].cards[0].id, { done: true })
    const writes: Board[] = []
    const io = {
      local: () => local,
      read: async () => structuredClone(disk),
      same,
      merge: mergeBoard,
      adopt: (b: Board) => (local = b),
      write: async (body: Board, at: Board) => {
        if (!same(at, disk)) throw CHANGED
        writes.push(body)
        disk = structuredClone(body)
        return disk
      },
    }
    const r = await saveMerged(io, base, false)
    expect(writes).toHaveLength(1)
    expect(disk.columns[0].cards.map((c) => [c.text, c.done])).toEqual([
      ['one', true],
      ['from the agent', false],
    ])
    expect(r.base).toEqual(disk)
  })
})

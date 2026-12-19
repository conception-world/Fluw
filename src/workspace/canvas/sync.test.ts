import { describe, expect, it } from 'vitest'
import type { Canvas } from '../formats'
import { History } from './history'
import { stable } from './model'
import { afterRead, canReload, type SyncState } from './sync'

const mine: Canvas = { nodes: [{ id: 'a', type: 'text', text: 'Hi', x: 0, y: 0, width: 100, height: 60, color: '3' }], edges: [] }
const idle = (saved: string): SyncState => ({ busy: false, pending: false, writing: false, saved })

describe('reload after a disk change', () => {
  it('waits during a drag or edit, with a pending save, or while writing', () => {
    const saved = stable(mine)
    expect(canReload({ ...idle(saved), busy: true })).toBe(false)
    expect(canReload({ ...idle(saved), pending: true })).toBe(false)
    expect(canReload({ ...idle(saved), writing: true })).toBe(false)
    expect(afterRead({ ...idle(saved), busy: true }, mine)).toBe('wait')
    expect(canReload(idle(saved))).toBe(true)
  })

  it('treats the echo of our own write as the same canvas even when Rust reorders keys', () => {
    const echo = JSON.parse('{"edges":[],"nodes":[{"color":"3","height":60,"id":"a","text":"Hi","type":"text","width":100,"x":0,"y":0}]}')
    expect(afterRead(idle(stable(mine)), echo)).toBe('same')
  })

  it('replaces the canvas when another writer changed it', () => {
    const agent: Canvas = { ...mine, nodes: [...mine.nodes, { id: 'b', type: 'link', url: 'https://x.dev', x: 0, y: 100, width: 200, height: 60 }] }
    expect(afterRead(idle(stable(mine)), agent)).toBe('replace')
  })

  it('keeps undo working when an edit is followed by its echo', () => {
    const history = new History<string>()
    const before = JSON.stringify(mine)
    const edited: Canvas = structuredClone(mine)
    edited.nodes[0].x = 40
    history.push(before)
    const saved = stable(edited)
    const echo = JSON.parse(JSON.stringify({ edges: [], nodes: [{ y: 0, x: 40, width: 100, type: 'text', text: 'Hi', id: 'a', height: 60, color: '3' }] }))
    const step = afterRead(idle(saved), echo)
    if (step === 'replace') history.clear()
    expect(step).toBe('same')
    expect(history.undo(JSON.stringify(edited))).toBe(before)
  })
})

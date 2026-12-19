import { describe, expect, it } from 'vitest'
import type { Canvas, CanvasNode } from '../formats'
import { History } from './history'
import { merge } from './merge'

const node = (id: string, p: Partial<CanvasNode> = {}): CanvasNode => ({ id, type: 'text', text: id, x: 0, y: 0, width: 100, height: 60, ...p })
const base: Canvas = { nodes: [node('a'), node('b'), node('c')], edges: [{ id: 'e1', fromNode: 'a', toNode: 'b' }] }
const clone = () => structuredClone(base)

describe('3-way merge of the canvas', () => {
  it('keeps a node the agent added while the user dragged another', () => {
    const local = clone()
    local.nodes[0].x = 200
    const disk = clone()
    disk.nodes.push(node('agent'))
    const out = merge(base, local, disk)
    expect(out.nodes.map((n) => n.id)).toEqual(['a', 'b', 'c', 'agent'])
    expect(out.nodes[0].x).toBe(200)
  })

  it('takes the agent edit on a node the user did not touch', () => {
    const local = clone()
    local.nodes[0].x = 200
    const disk = clone()
    disk.nodes[1].text = 'from the agent'
    const out = merge(base, local, disk)
    expect(out.nodes[0].x).toBe(200)
    expect(out.nodes[1].text).toBe('from the agent')
  })

  it('lets the local change win on the same node', () => {
    const local = clone()
    local.nodes[2].text = 'mine'
    const disk = clone()
    disk.nodes[2].text = 'theirs'
    expect(merge(base, local, disk).nodes[2].text).toBe('mine')
  })

  it('removes a node the agent deleted and the user left alone, and one the user deleted', () => {
    const local = clone()
    local.nodes = local.nodes.filter((n) => n.id !== 'a')
    local.edges = []
    const disk = clone()
    disk.nodes = disk.nodes.filter((n) => n.id !== 'c')
    disk.nodes[1].text = 'agent edit on b'
    const out = merge(base, local, disk)
    expect(out.nodes.map((n) => n.id)).toEqual(['b'])
    expect(out.nodes[0].text).toBe('agent edit on b')
    expect(out.edges).toEqual([])
  })

  it('merges top-level fields the same way', () => {
    const b = { ...clone(), theme: 'dark', keep: 1 }
    const local = { ...clone(), theme: 'light', keep: 1 }
    const disk = { ...clone(), theme: 'dark', keep: 2, added: true }
    expect(merge(b, local, disk)).toMatchObject({ theme: 'light', keep: 2, added: true })
  })

  it('starts undo from the merged canvas so Ctrl+Z cannot drop the agent change', () => {
    const history = new History<string>()
    history.push(JSON.stringify(base))
    const local = clone()
    local.nodes[0].x = 200
    const disk = clone()
    disk.nodes.push(node('agent'))
    const merged = merge(base, local, disk)
    history.clear()
    expect(history.undo(JSON.stringify(merged))).toBeUndefined()
  })
})

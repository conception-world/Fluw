import { describe, expect, it } from 'vitest'
import type { Canvas } from '../formats'
import { History } from './history'
import { cardTitle, domain, kindOf, toggleNodeTask } from './model'

const node = (p: object) => ({ id: 'a', type: 'file' as const, x: 0, y: 0, width: 1, height: 1, ...p })

describe('canvas nodes', () => {
  it('tells node kinds apart', () => {
    expect(kindOf(node({ file: 'Vault/References/shop.png' }))).toBe('image')
    expect(kindOf(node({ file: 'Notes/Shop UI.md' }))).toBe('note')
    expect(kindOf(node({ file: 'Kanban/Update 3.md', subpath: '#^k3f9a2' }))).toBe('card')
    expect(kindOf(node({ file: 'Kanban/Update 3.md' }))).toBe('board')
    expect(kindOf(node({ type: 'text', text: 'x', color: '3' }))).toBe('sticky')
    expect(kindOf(node({ type: 'text', text: 'x', color: '1' }))).toBe('text')
    expect(kindOf(node({ type: 'text', text: 'x', color: '#ff0000' }))).toBe('text')
    expect(kindOf(node({ type: 'drawing' as 'file' }))).toBe('unknown')
  })

  it('shows a card title without tags or links', () => {
    expect(cardTitle('Shop UI #ui [[Shop UI]]')).toBe('Shop UI')
    expect(cardTitle('[[Shop UI|Shop]] #ui')).toBe('Shop')
    expect(domain('https://www.create.roblox.com/docs')).toBe('create.roblox.com')
  })

  it('toggles a checklist line in a text node and undoes it through the history', () => {
    const canvas: Canvas = { nodes: [node({ id: 't', type: 'text', text: '- [ ] a\n- [ ] b' })], edges: [] }
    const history = new History<string>()
    history.push(JSON.stringify(canvas))
    expect(toggleNodeTask(canvas, 't', 1)).toBe(true)
    expect(canvas.nodes[0].text).toBe('- [ ] a\n- [x] b')
    expect(toggleNodeTask(canvas, 't', 0)).toBe(true)
    expect(toggleNodeTask(canvas, 't', 9)).toBe(false)
    expect(JSON.parse(history.undo(JSON.stringify(canvas))!).nodes[0].text).toBe('- [ ] a\n- [ ] b')
  })

  it('toggles a task in a post-it node', () => {
    const canvas: Canvas = { nodes: [node({ id: 's', type: 'text', color: '3', text: '- [ ] a' })], edges: [] }
    expect(toggleNodeTask(canvas, 's', 0)).toBe(true)
    expect(canvas.nodes[0].text).toBe('- [x] a')
  })
})

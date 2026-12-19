import { describe, expect, it } from 'vitest'
import { checkAttachment, filter, mentionItems, trigger } from './suggest'

describe('trigger', () => {
  it('finds slash only at the start', () => {
    expect(trigger('/he', 3)).toEqual({ kind: '/', query: 'he', from: 0 })
    expect(trigger('a /he', 5)).toBeNull()
    expect(trigger('/a b', 4)).toBeNull()
  })
  it('finds @ after whitespace or at the start', () => {
    expect(trigger('see @src/a', 10)).toEqual({ kind: '@', query: 'src/a', from: 4 })
    expect(trigger('@x', 2)).toEqual({ kind: '@', query: 'x', from: 0 })
    expect(trigger('a@b', 3)).toBeNull()
    expect(trigger('see @src/a', 5)).toEqual({ kind: '@', query: '', from: 4 })
  })
})

describe('filter', () => {
  const items = ['zeta', 'Beta', 'alpha', 'abeta']
  it('puts prefix matches first, then contains', () => {
    expect(filter(items, 'be', (s) => s)).toEqual(['Beta', 'abeta'])
    expect(filter(items, 'A', (s) => s)).toEqual(['abeta', 'alpha', 'Beta', 'zeta'])
  })
  it('searches the extra text and caps at 50', () => {
    expect(filter([{ n: 'a', d: 'hello' }], 'ell', (x) => x.n, (x) => x.d)).toHaveLength(1)
    const many = Array.from({ length: 80 }, (_, i) => 'a' + i)
    expect(filter(many, 'a', (s) => s)).toHaveLength(50)
  })
})

describe('filter at scale', () => {
  it('returns the first 50 in order for an empty query over many items', () => {
    const many = Array.from({ length: 20000 }, (_, i) => 'f' + String(i).padStart(5, '0'))
    const start = Date.now()
    const r = filter(many.slice().reverse(), '', (s) => s)
    expect(Date.now() - start).toBeLessThan(1000)
    expect(r).toHaveLength(50)
    expect(r[0]).toBe('f00000')
    expect(r[49]).toBe('f00049')
  })
})

describe('checkAttachment', () => {
  const MB = 1024 * 1024
  it('enforces limits', () => {
    expect(checkAttachment('a.PNG', 6 * MB, 0)).toBe('Image over 5 MB')
    expect(checkAttachment('a.png', 5 * MB, 0)).toBeNull()
    expect(checkAttachment('a.zip', 51 * MB, 0)).toBe('File over 50 MB')
    expect(checkAttachment('a.zip', 6 * MB, 10)).toBe('Up to 10 attachments per message')
    expect(checkAttachment('a.zip', 1, 9)).toBeNull()
  })
})

describe('mentionItems', () => {
  const roles = [
    { name: 'tester', description: 'Writes tests' },
    { name: 'reviewer', description: 'Reviews diffs' },
  ]
  it('lists roles before files', () => {
    expect(mentionItems(roles, ['src/test.ts', 'a.ts'], 'te')).toEqual([
      { name: 'tester', description: 'Writes tests', role: true },
      { name: 'src/test.ts', description: '' },
    ])
  })
  it('matches a role by its description and shows every role for an empty query', () => {
    expect(mentionItems(roles, [], 'diffs').map((i) => i.name)).toEqual(['reviewer'])
    expect(mentionItems(roles, ['a.ts'], '').map((i) => i.name)).toEqual(['reviewer', 'tester', 'a.ts'])
  })
})

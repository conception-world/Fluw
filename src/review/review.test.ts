import { describe, expect, it } from 'vitest'
import type { Item } from '../chat/types'
import { chipText, defaultBase, fixMessage, latest, lineNumbers, othersByPath, othersText, points, restoreLabel, sinceLabel, splitPath, statusLetter } from './review'

const user = (text: string, checkpoint?: string): Item => ({ kind: 'user', text, attachments: [], checkpoint })
const items: Item[] = [
  user('first task', 'aaa'),
  { kind: 'text', text: 'ok' },
  user('\n  second task\nmore', 'bbb'),
  user('no repo here'),
  user('third', 'ccc'),
]

describe('points', () => {
  it('lists checkpoints newest first and labels the oldest as the start', () => {
    expect(points(items, null)).toEqual([
      { sha: 'ccc', label: 'third' },
      { sha: 'bbb', label: 'second task' },
      { sha: 'aaa', label: 'Start of chat' },
    ])
  })
  it('puts the review base first', () => {
    expect(points(items, 'rrr')[0]).toEqual({ sha: 'rrr', label: 'Last commit from review' })
    expect(points(items, 'rrr')).toHaveLength(4)
  })
  it('is empty without checkpoints', () => {
    expect(points([user('x')], null)).toEqual([])
  })
})

describe('defaultBase', () => {
  it('prefers the review base, then the oldest checkpoint', () => {
    expect(defaultBase(items, 'rrr')).toBe('rrr')
    expect(defaultBase(items, null)).toBe('aaa')
    expect(defaultBase([user('x')], null)).toBeNull()
  })
})

describe('labels', () => {
  it('restoreLabel takes the first non empty line, cut at 60', () => {
    expect(restoreLabel('\n\n hi \nthere')).toBe('hi')
    const long = 'x'.repeat(70)
    expect(restoreLabel(long)).toBe('x'.repeat(60) + '…')
    expect(restoreLabel('x'.repeat(60))).toBe('x'.repeat(60))
  })
  it('sinceLabel', () => {
    expect(sinceLabel({ sha: 'a', label: 'third' })).toBe('Changes since third')
    expect(sinceLabel(undefined)).toBe('Changes')
  })
})

describe('fixMessage', () => {
  it('lists only failed checks', () => {
    expect(
      fixMessage([
        { name: 'Selene', ok: true, output: '' },
        { name: 'StyLua', ok: false, output: 'diff' },
        { name: 'Tests', ok: false, output: 'boom' },
      ]),
    ).toBe('These checks failed. Fix them:\n\n### StyLua\n```\ndiff\n```\n\n### Tests\n```\nboom\n```')
  })
})

describe('latest', () => {
  it('only the newest ticket is current', () => {
    const g = latest()
    const a = g.next()
    const b = g.next()
    expect(g.is(a)).toBe(false)
    expect(g.is(b)).toBe(true)
    expect(g.is(g.current())).toBe(true)
  })
})

describe('paths and numbers', () => {
  it('letters the status', () => {
    expect(['modified', 'added', 'deleted'].map((s) => statusLetter(s as 'added'))).toEqual(['M', 'A', 'D'])
  })
  it('splits name and folder', () => {
    expect(splitPath('src/server/Pet.luau')).toEqual({ name: 'Pet.luau', dir: 'src/server' })
    expect(splitPath('init.luau')).toEqual({ name: 'init.luau', dir: '' })
  })
  it('numbers by new file line and skips removed lines', () => {
    expect(lineNumbers([' ', '-', '+', '+', ' '], 12)).toEqual([12, null, 13, 14, 15])
  })
})

describe('othersText', () => {
  it('names one chat and one file', () => {
    expect(othersText([{ chat: 'c1', title: 'Dash', paths: ['a.luau'] }], 'Restoring')).toBe(
      'Dash also changed a.luau after this point. Restoring will undo its work too.',
    )
  })
  it('lists several files and chats', () => {
    const t = othersText(
      [
        { chat: 'c1', title: 'Dash', paths: ['a.luau', 'b.luau'] },
        { chat: 'c2', title: 'Shop', paths: ['b.luau'] },
      ],
      'Discarding',
    )
    expect(t).toBe('Dash also changed a.luau, b.luau after this point. Shop also changed b.luau after this point. Discarding will undo their work too.')
  })
})

describe('othersByPath', () => {
  it('groups chat titles per file and the chip shows the first', () => {
    const by = othersByPath([
      { chat: 'c1', title: 'Dash', paths: ['a.luau', 'b.luau'] },
      { chat: 'c2', title: 'Shop', paths: ['b.luau'] },
    ])
    expect(by).toEqual({ 'a.luau': ['Dash'], 'b.luau': ['Dash', 'Shop'] })
    expect(chipText(by['a.luau'])).toBe('also in Dash')
    expect(chipText(by['b.luau'])).toBe('also in Dash +1')
  })
})

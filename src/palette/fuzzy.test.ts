import { describe, expect, it } from 'vitest'
import { filterFiles, fuzzy, matchNames, parseQuery, parts } from './fuzzy'

describe('fuzzy', () => {
  it('prefers a name match over a folder match', () => {
    const hits = filterFiles('shop', ['shop/readme.md', 'src/ui/shop.luau'])
    expect(hits[0].path).toBe('src/ui/shop.luau')
  })
  it('prefers consecutive letters', () => {
    const a = fuzzy('abc', 'abc')!
    const b = fuzzy('abc', 'a_b_c')!
    expect(a.score).toBeGreaterThan(b.score)
  })
  it('returns the matched indices and rejects misses', () => {
    expect(fuzzy('hd', 'hud')!.indices).toEqual([0, 2])
    expect(fuzzy('zz', 'hud')).toBeNull()
  })
  it('splits a name into highlighted and plain runs', () => {
    expect(parts('hud', [0, 2])).toEqual([{ text: 'h', on: true }, { text: 'u', on: false }, { text: 'd', on: true }])
    expect(parts('abc', [0, 1])).toEqual([{ text: 'ab', on: true }, { text: 'c', on: false }])
    expect(parts('', [])).toEqual([])
  })
  it('parses a trailing :N', () => {
    expect(parseQuery('shop:42')).toEqual({ text: 'shop', line: 42 })
    expect(parseQuery('shop')).toEqual({ text: 'shop', line: null })
    expect(parseQuery(':7')).toEqual({ text: '', line: 7 })
  })
})

describe('matchNames', () => {
  const notes = [{ name: 'Rebirth flow' }, { name: 'Rebalance notes' }, { name: 'Shop UI' }]

  it('offers to create a note unless one has exactly that name', () => {
    expect(matchNames('reb', notes)).toMatchObject({ create: true, hits: [{ item: { name: 'Rebirth flow' } }, { item: { name: 'Rebalance notes' } }] })
    expect(matchNames('  rebirth FLOW ', notes).create).toBe(false)
    expect(matchNames('', notes)).toMatchObject({ create: false, hits: { length: 3 } })
    expect(matchNames('zzz', notes)).toEqual({ create: true, hits: [] })
  })
})

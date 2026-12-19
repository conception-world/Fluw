import { describe, expect, it } from 'vitest'
import { parts, sampleSearch } from './search'

const m = (col: number, len: number, shift: number, text: string) => ({ line: 1, col, len, shift, text })

describe('parts', () => {
  it('splits the line around the match', () => {
    expect(parts(m(7, 3, 0, 'local foo = 1'))).toEqual({ before: 'local ', match: 'foo', after: ' = 1' })
  })

  it('accounts for the shift of trimmed or cut text', () => {
    expect(parts(m(3, 3, 2, 'foo bar'))).toEqual({ before: '', match: 'foo', after: ' bar' })
    expect(parts(m(101, 6, 60, 'x'.repeat(40) + 'needle' + 'z'))).toEqual({ before: 'x'.repeat(40), match: 'needle', after: 'z' })
  })

  it('shows the plain text when the match is outside it', () => {
    expect(parts(m(50, 3, 0, 'short'))).toEqual({ before: 'short', match: '', after: '' })
  })
})

describe('sampleSearch', () => {
  const read = async (path: string) => ({ 'a.luau': 'Hello\nhello()', 'b.md': 'none' })[path] ?? ''
  const query = { text: 'hello', regex: false, caseSensitive: false, include: '' }

  it('finds matches per file', async () => {
    const r = await sampleSearch(query, ['a.luau', 'b.md'], read)
    expect(r.files).toEqual([{ path: 'a.luau', matches: [{ line: 1, col: 1, len: 5, shift: 0, text: 'Hello' }, { line: 2, col: 1, len: 5, shift: 0, text: 'hello()' }] }])
    expect(r.truncated).toBe(false)
  })

  it('keeps the match within 10 units of the start of the text', async () => {
    const r = await sampleSearch({ ...query, text: 'needle' }, ['n'], async () => `    ${'a'.repeat(35)}needle`)
    const hit = r.files[0].matches[0]
    expect(hit.col - 1 - hit.shift).toBe(10)
    expect(parts(hit).match).toBe('needle')
  })

  it('does not trim past a match inside the indentation', async () => {
    const r = await sampleSearch({ ...query, text: '\\t', regex: true }, ['n'], async () => '\t\tfoo')
    const hit = r.files[0].matches[0]
    expect(hit.shift).toBe(0)
    expect(parts(hit).match).toBe('\t')
  })

  it('rejects an invalid regex', async () => {
    await expect(sampleSearch({ ...query, text: '(', regex: true }, ['a.luau'], read)).rejects.toThrow()
  })
})

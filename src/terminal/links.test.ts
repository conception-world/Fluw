import { describe, expect, it } from 'vitest'
import { findLinks } from './links'

describe('findLinks', () => {
  it('finds a link on one row', () => {
    expect(findLinks(['visit: https://claude.ai/oauth?x=1.'], 80, 3)).toEqual([
      { url: 'https://claude.ai/oauth?x=1', start: { x: 8, y: 3 }, end: { x: 34, y: 3 } },
    ])
  })

  it('joins a link that wraps over rows', () => {
    const url = 'https://auth.openai.com/oauth/authorize?client_id=abc&state=xyz'
    const rows = [`go ${url.slice(0, 27)}`, url.slice(27, 57), url.slice(57)]
    const [link] = findLinks(rows, 30, 10)
    expect(link.url).toBe(url)
    expect(link.start).toEqual({ x: 4, y: 10 })
    expect(link.end).toEqual({ x: url.length - 57, y: 12 })
  })

  it('ignores rows without links', () => {
    expect(findLinks(['Paste code here if prompted >'], 80, 1)).toEqual([])
  })
})

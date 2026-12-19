import { describe, expect, it } from 'vitest'
import { fence, hunks, inlineId, inlinePrompt, rangeChanged, replyCode } from './inline'

describe('inlineId', () => {
  it('matches the event name rules', () => {
    for (const n of [1, 2, 99]) expect(inlineId(n)).toMatch(/^[\w:/-]+$/)
    expect(inlineId(1, Date.now())).not.toContain('.')
  })
})

describe('inlinePrompt', () => {
  const base = { path: 'src/a.luau', from: 4, lang: 'luau', before: ['a', 'b'], lines: ['local x = 1', 'print(x)'], after: ['c'], ask: ' rename x ' }

  it('names the path, lines, request and context', () => {
    const p = inlinePrompt(base)
    expect(p).toContain('`src/a.luau` (lines 4 to 5, luau)')
    expect(p).toContain('Prompt: rename x')
    expect(p).toContain('Before the excerpt (do not return it):\n```luau\na\nb\n```')
    expect(p).toContain('Current excerpt:\n```luau\nlocal x = 1\nprint(x)\n```')
    expect(p).toContain('After the excerpt (do not return it):\n```luau\nc\n```')
  })

  it('uses a single line label and skips empty context', () => {
    const p = inlinePrompt({ ...base, from: 7, lines: ['x'], before: [], after: [] })
    expect(p).toContain('(line 7, luau)')
    expect(p).not.toContain('Before the excerpt')
    expect(p).not.toContain('After the excerpt')
  })

  it('widens the fence around backticks', () => {
    expect(fence('a ``` b')).toBe('````\na ``` b\n````')
  })
})

describe('replyCode', () => {
  it('takes the fenced block and ignores prose around it', () => {
    expect(replyCode('Sure:\n```lua\nlocal count = 1\n  print(count)\n```\nDone.')).toEqual(['local count = 1', '  print(count)'])
  })
  it('takes the last block', () => {
    expect(replyCode('```\nold\n```\nthen\n```\nnew\n```')).toEqual(['new'])
  })
  it('accepts a reply without a fence', () => {
    expect(replyCode('local count = 1\nprint(count)\n')).toEqual(['local count = 1', 'print(count)'])
  })
  it('handles CRLF and an empty block', () => {
    expect(replyCode('```\r\na\r\n```')).toEqual(['a'])
    expect(replyCode('```\n```')).toEqual([])
  })
  it('rejects empty replies and unclosed fences', () => {
    expect(replyCode('  \n')).toBeNull()
    expect(replyCode('```lua\nlocal x')).toBeNull()
  })
})

describe('rangeChanged', () => {
  it('is false for equal text, ignoring the line ending', () => {
    expect(rangeChanged('a\nb', 'a\r\nb')).toBe(false)
  })
  it('is true when a line differs', () => {
    expect(rangeChanged('a\nb', 'a\nc')).toBe(true)
    expect(rangeChanged('a', 'a\n')).toBe(true)
  })
})

describe('hunks', () => {
  it('finds changed blocks', () => {
    expect(hunks(['a', 'b', 'c'], ['a', 'x', 'c'])).toEqual([{ at: 1, del: 1, add: ['x'] }])
    expect(hunks(['a'], ['a', 'b'])).toEqual([{ at: 1, del: 0, add: ['b'] }])
    expect(hunks(['a'], ['a'])).toEqual([])
  })
})

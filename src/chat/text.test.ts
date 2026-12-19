import { describe, expect, it } from 'vitest'
import { inline, contextLabel, dayLabel, isLuau, luau, markdown, modelLabel, metaLine, statusLabel, accountLabel } from './text'
import type { ChatMeta } from './types'

describe('markdown', () => {
  it('escapes html and opens links outside', () => {
    expect(markdown('<b>x</b>')).not.toContain('<b>')
    const html = markdown('see https://a.com and [b](https://b.com)')
    expect(html.match(/target="_blank"/g)).toHaveLength(2)
    expect(html.match(/rel="noopener noreferrer"/g)).toHaveLength(2)
    expect(markdown('[x](javascript:alert(1))')).not.toContain('<a')
  })
  it('renders remote images as links', () => {
    const html = markdown('![logo](https://a.com/x.png)')
    expect(html).not.toContain('<img')
    expect(html).toContain('<a href="https://a.com/x.png"')
    expect(html).toContain('>logo</a>')
    expect(markdown('![x](//host/x.png)')).not.toContain('<img')
    expect(markdown('![x](x.png)')).not.toContain('<img')
  })
  it('renders code blocks as pre.code', () => {
    const html = markdown('```lua\nlocal a = "<x>"\n```')
    expect(html).toContain('<pre class="code" data-lang="lua">')
    expect(html).toContain('&lt;x&gt;')
  })
})

describe('inline', () => {
  it('renders code spans and escapes html', () => {
    expect(inline('Changed with `execute_luau`.')).toBe('Changed with <code>execute_luau</code>.')
    expect(inline('<b>x</b>')).not.toContain('<b>')
  })
})

describe('luau', () => {
  it('tokenizes a line', () => {
    const t = luau('local x = print("hi", 42) -- note')
    const cls = (text: string) => t.find((k) => k.text === text)?.cls
    expect(cls('local')).toBe('kw')
    expect(cls('print')).toBe('bi')
    expect(cls('"hi"')).toBe('str')
    expect(cls('42')).toBe('num')
    expect(cls('-- note')).toBe('cm')
    expect(cls('x')).toBeUndefined()
    expect(t.map((k) => k.text).join('')).toBe('local x = print("hi", 42) -- note')
  })
  it('marks function calls and method calls', () => {
    const t = luau('obj:Run(1) foo(2) if (a) then')
    const cls = (text: string) => t.find((k) => k.text === text)?.cls
    expect(cls('Run')).toBe('fn')
    expect(cls('foo')).toBe('fn')
    expect(cls('if')).toBe('kw')
    expect(cls('obj')).toBeUndefined()
  })
  it('handles hex, exponent and backtick strings', () => {
    const cls = (s: string, text: string) => luau(s).find((k) => k.text === text)?.cls
    expect(cls('x = 0xFF', '0xFF')).toBe('num')
    expect(cls('x = 1e5', '1e5')).toBe('num')
    expect(cls('x = `a b`', '`a b`')).toBe('str')
  })
  it('detects luau files', () => {
    expect(isLuau('a/b.luau')).toBe(true)
    expect(isLuau('b.lua')).toBe(true)
    expect(isLuau('b.ts')).toBe(false)
  })
})

describe('labels', () => {
  it('context', () => {
    expect(contextLabel(1, 0)).toBeNull()
    expect(contextLabel(50, 200)).toBe('25% context')
    expect(contextLabel(500, 200)).toBe('100% context')
  })
  it('model', () => {
    const models = [{ value: 'x', displayName: 'Custom X', description: '', efforts: [] }]
    expect(modelLabel('x', models)).toBe('Custom X')
    expect(modelLabel('claude-opus-5-5', models)).toBe('Opus 5.5')
    expect(modelLabel('claude-fable-5-2', [])).toBe('Fable 5.2')
    expect(modelLabel('', models)).toBe('Default')
  })
  it('day', () => {
    const now = new Date(2026, 11, 16, 15).getTime()
    expect(dayLabel(new Date(2026, 11, 16, 1).getTime(), now)).toBe('Today')
    expect(dayLabel(new Date(2026, 11, 15, 23).getTime(), now)).toBe('Yesterday')
    expect(dayLabel(new Date(2026, 11, 14).getTime(), now)).toBe('Mon, Dec 14')
  })
  it('status and meta', () => {
    const c = { status: 'idle', model: 'x', activeModel: '', contextTokens: 50, contextWindow: 200, costUsd: 0.42 } as ChatMeta
    expect(statusLabel(c, false)).toBe('')
    expect(statusLabel(c, true)).toBe('Done')
    expect(statusLabel({ ...c, status: 'waiting' }, false)).toBe('Waiting for you')
    expect(metaLine(c, [{ value: 'x', displayName: 'Custom X', description: '', efforts: [] }])).toBe('Custom X · 25% context')
    expect(metaLine({ ...c, contextTokens: 0 }, [])).toBe('x')
    expect(metaLine({ ...c, operator: 'free', activeModel: 'llama-70b' }, [])).toBe('llama-70b · 25% context')
  })
})

describe('accountLabel', () => {
  const account = (id: string, provider: 'claude' | 'codex', label: string) => ({ id, provider, label }) as never
  const list = [account('claude', 'claude', 'Personal'), account('c2', 'claude', 'Studio'), account('codex', 'codex', 'Personal')]
  const chat = (p: Partial<ChatMeta>) => ({ operator: 'claude', account: null, fallback: false, ...p }) as ChatMeta
  it('names the account only when the provider has more than one', () => {
    expect(accountLabel(chat({}), list)).toBe('Personal')
    expect(accountLabel(chat({ account: 'c2' }), list)).toBe('Studio')
    expect(accountLabel(chat({ operator: 'codex' }), list)).toBe('')
  })
  it('stays quiet on free models and for an account that is gone', () => {
    expect(accountLabel(chat({ operator: 'free', account: 'c2' }), list)).toBe('')
    expect(accountLabel(chat({ fallback: true, account: 'c2' }), list)).toBe('')
    expect(accountLabel(chat({ account: 'gone' }), list)).toBe('Personal')
  })
})

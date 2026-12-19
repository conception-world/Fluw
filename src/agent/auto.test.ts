import { describe, expect, it } from 'vitest'
import { sameAs } from './auto.svelte'
import { BUILT_IN, DEFAULT_RULES, optionOf, parseRules, pick, picks, ruleLines } from './auto'

const ALL = ['claude', 'codex', 'free'] as const

describe('optionOf', () => {
  it('reads agent, model and effort', () => {
    expect(optionOf('codex gpt-5.5 medium')).toEqual({ agent: 'codex', model: 'gpt-5.5', effort: 'medium' })
    expect(optionOf('claude opus')).toEqual({ agent: 'claude', model: 'opus', effort: '' })
    expect(optionOf('Free')).toEqual({ agent: 'free', model: '', effort: '' })
    expect(optionOf('claude high')).toEqual({ agent: 'claude', model: '', effort: 'high' })
  })
  it('rejects gemini and extra words', () => {
    expect(optionOf('gemini flash')).toBeNull()
    expect(optionOf('claude a b')).toBeNull()
  })
})

describe('parseRules', () => {
  it('parses the built-in rules without problems', () => {
    expect(BUILT_IN.problems).toEqual([])
    expect(BUILT_IN.rules[0].name).toBe('Simple')
    expect(BUILT_IN.rules[0].options).toEqual([
      { agent: 'free', model: '', effort: '' },
      { agent: 'claude', model: 'haiku', effort: '' },
    ])
    expect(BUILT_IN.fallback.options[0]).toEqual({ agent: 'claude', model: 'sonnet', effort: 'medium' })
    expect(DEFAULT_RULES).toContain('## Default')
  })
  it('accepts the Portuguese keys and Padrão', () => {
    const r = parseRules('## Erro\nPalavras: erro, quebrou\nUsar: codex high\n\n## Padrão\nUsar: claude\n')
    expect(r.problems).toEqual([])
    expect(r.rules[0]).toEqual({ name: 'Erro', words: ['erro', 'quebrou'], options: [{ agent: 'codex', model: '', effort: 'high' }] })
    expect(r.fallback.options[0].agent).toBe('claude')
  })
  it('reports problems naming the rule and falls back to the app default', () => {
    const r = parseRules('## A\nUse: claude\n\n## B\nWords: x\n\n## C\nWords: y\nUse: gemini\n')
    expect(r.problems).toEqual([
      '.fluw/auto.md: rule A has no Words line.',
      '.fluw/auto.md: rule B has no Use line.',
      `.fluw/auto.md: in rule C, couldn't understand "gemini". Write agent, model and effort, like claude opus high.`,
      '.fluw/auto.md: the Default rule is missing; Fluw uses its own.',
    ])
    expect(r.fallback).toEqual(BUILT_IN.fallback)
  })
})

describe('pick', () => {
  const rules = parseRules(
    '## Bug\nWords: crash, .luau, erro\nUse: codex gpt-5.5 high, claude opus high\n\n## UI\nWords: layout\nUse: claude sonnet\n\n## Default\nUse: claude sonnet medium\n',
  )
  it('the first matching rule wins', () => {
    const p = pick('the layout crash', rules, [...ALL])
    expect(p).toEqual({ operator: 'codex', model: 'gpt-5.5', effort: 'high', rule: 'Bug', reason: 'Rule Bug ("crash")' })
  })
  it('ignores case and accents', () => {
    expect(pick('Houve um ERRO', rules, [...ALL]).rule).toBe('Bug')
    expect(pick('ERRÓ', parseRules('## A\nWords: erro\nUse: free\n\n## Default\nUse: claude\n'), [...ALL]).rule).toBe('A')
  })
  it('matches at the start of a word only', () => {
    expect(pick('a decrash happened', rules, [...ALL]).rule).toBe('Default')
    expect(pick('crashes again', rules, [...ALL]).rule).toBe('Bug')
  })
  it('matches a word that starts with a symbol anywhere', () => {
    expect(pick('edit foo.luau', rules, [...ALL]).reason).toBe('Rule Bug (".luau")')
  })
  it('uses the default rule when nothing matches', () => {
    expect(pick('hello', rules, [...ALL])).toEqual({ operator: 'claude', model: 'sonnet', effort: 'medium', rule: 'Default', reason: 'Rule Default' })
  })
  it('skips an option whose CLI is not installed and says so', () => {
    const p = pick('crash', rules, ['claude', 'free'])
    expect(p.operator).toBe('claude')
    expect(p.model).toBe('opus')
    expect(p.reason).toBe('Rule Bug ("crash"); Codex not installed')
  })
  it('falls to the claude default when nothing is installed', () => {
    expect(pick('crash', rules, []).operator).toBe('claude')
  })
  it('counts an attached image as the word image', () => {
    expect(pick('look', BUILT_IN, [...ALL], true).rule).toBe('Image')
    expect(pick('look', BUILT_IN, [...ALL]).rule).toBe('Default')
  })
  it('built-in: simple tasks go to free', () => {
    expect(pick('fix a typo in this comment', BUILT_IN, [...ALL]).operator).toBe('free')
  })
  it('built-in: simple tasks go to claude haiku while free is not available', () => {
    const p = pick('fix a typo in this comment', BUILT_IN, ['claude', 'codex'])
    expect([p.operator, p.model]).toEqual(['claude', 'haiku'])
  })
  it('lists every installed option for the menu', () => {
    expect(picks('crash', rules, [...ALL]).map((p) => p.operator)).toEqual(['codex', 'claude'])
  })
})

describe('ruleLines', () => {
  it('shows words, agent, model and effort, and the default as *', () => {
    const lines = ruleLines(parseRules('## A\nWords: x, y\nUse: codex gpt-5.5 medium\n\n## Default\nUse: claude sonnet\n'))
    expect(lines).toEqual([
      { words: 'x, y', to: 'codex · gpt-5.5 · medium' },
      { words: '*', to: 'claude · sonnet' },
    ])
  })
})

describe('sameAs', () => {
  it('a pick without model or effort does not match a chat with stale ones', () => {
    const p = { operator: 'free' as const, model: null, effort: null }
    expect(sameAs({ operator: 'free', model: 'opus', effort: 'high' }, p)).toBe(false)
    expect(sameAs({ operator: 'free', model: '', effort: '' }, p)).toBe(true)
  })
})

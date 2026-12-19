import { describe, expect, it } from 'vitest'
import { DEFAULT_SETTINGS } from '../settings/ipc'
import { bar, chipAccount, clock, dayBars, inUseId, leftText, maskEmail, newer, parsePercent, rowStates, stateText } from './format'
import type { Account } from './ipc'

const NOW = 1_800_000_000

const account = (over: Partial<Account> = {}): Account => ({
  id: 'a',
  provider: 'claude',
  label: 'Personal',
  email: null,
  plan: null,
  primary: false,
  loggedIn: true,
  windows: [],
  readAt: 0,
  limitedUntil: null,
  ...over,
})

const usage = (five: number, week: number, fiveReset: number | null = NOW + 3600) => [
  { key: 'five_hour', label: '5 hours', percent: five, resetsAt: fiveReset, blocked: five >= 100 },
  { key: 'seven_day', label: 'Weekly', percent: week, resetsAt: NOW + 86_400 * 3, blocked: week >= 100 },
]

describe('maskEmail', () => {
  it('keeps two letters and the domain', () => {
    expect(maskEmail('maria@example.com')).toBe('ma•••@example.com')
    expect(maskEmail('st@outlook.com')).toBe('s•••@outlook.com')
    expect(maskEmail('a@b.co')).toBe('a•••@b.co')
  })
  it('handles missing and odd values', () => {
    expect(maskEmail(null)).toBe('')
    expect(maskEmail('no-at-sign')).toBe('no-at-sign')
  })
})

describe('bars', () => {
  it('shows percent and the time left', () => {
    expect(bar(usage(82, 0)[0], NOW)).toEqual({ percent: 82, text: '82% · 1h', warn: true })
    expect(bar({ ...usage(82, 0)[0], resetsAt: NOW + 4320 }, NOW).text).toBe('82% · 1h 12m')
    expect(bar({ ...usage(82, 0)[0], resetsAt: NOW + 7500 }, NOW).text).toBe('82% · 2h 05m')
    expect(bar({ ...usage(27, 0)[0], resetsAt: NOW + 600 }, NOW).text).toBe('27% · 10m')
  })
  it('turns warn at 80 and not before', () => {
    expect(bar(usage(79.4, 0)[0], NOW).warn).toBe(false)
    expect(bar(usage(80, 0)[0], NOW).warn).toBe(true)
  })
  it('drops the time at zero, treats a passed reset as zero and a missing window as a dash', () => {
    expect(bar(usage(0, 0)[0], NOW).text).toBe('0%')
    expect(bar(usage(95, 0, NOW - 5)[0], NOW)).toEqual({ percent: 0, text: '0%', warn: false })
    expect(bar(undefined, NOW).text).toBe('—')
  })
  it('names the weekday when more than a day away', () => {
    const at = Math.floor(new Date(2026, 11, 7, 12).getTime() / 1000)
    expect(leftText(at, at - 90_000)).toBe('Mon')
    expect(leftText(null, NOW)).toBe('')
  })
  it('clamps the percent', () => {
    expect(bar({ ...usage(130, 0)[0] }, NOW).percent).toBe(100)
  })
})

describe('parsePercent', () => {
  it('accepts 50 to 100 with or without the sign', () => {
    expect(parsePercent('90')).toBe(90)
    expect(parsePercent(' 50% ')).toBe(50)
    expect(parsePercent('100%')).toBe(100)
  })
  it('refuses the rest', () => {
    for (const bad of ['49', '101', '', 'abc', '9.5', '-5']) expect(parsePercent(bad)).toBeNull()
  })
})

describe('row states', () => {
  const claude = [
    account({ id: 'a', windows: usage(82, 41) }),
    account({ id: 'b', windows: usage(0, 18) }),
    account({ id: 'c', loggedIn: false }),
  ]

  it('marks in use, next and sign in', () => {
    const states = rowStates(claude, 'a', DEFAULT_SETTINGS, NOW)
    expect(states.get('a')).toEqual({ kind: 'use' })
    expect(states.get('b')).toEqual({ kind: 'next' })
    expect(states.get('c')).toEqual({ kind: 'signin' })
    expect(stateText(states.get('c')!)).toBe('Sign in')
  })

  it('shows Limit with the reset time and moves Next past it', () => {
    const list = [account({ id: 'a', windows: usage(100, 63, NOW + 7200) }), ...claude.slice(1)]
    const states = rowStates(list, 'b', DEFAULT_SETTINGS, NOW)
    expect(states.get('a')).toEqual({ kind: 'limit', until: NOW + 7200 })
    expect(stateText(states.get('a')!)).toBe(`Limit · ${clock(NOW + 7200)}`)
    expect(states.get('b')).toEqual({ kind: 'use' })
  })

  it('limits by a lowered trigger and by a marked time', () => {
    const lowered = { ...DEFAULT_SETTINGS, switchAt: { fiveHour: 80, weekly: 100 } }
    expect(rowStates(claude, 'b', lowered, NOW).get('a')?.kind).toBe('limit')
    const marked = [account({ id: 'a', limitedUntil: NOW + 60 })]
    expect(rowStates(marked, null, DEFAULT_SETTINGS, NOW).get('a')).toEqual({ kind: 'limit', until: NOW + 60 })
    expect(rowStates(marked, null, DEFAULT_SETTINGS, NOW + 61).get('a')?.kind).toBe('next')
  })

  it('gives only one Next', () => {
    const list = [account({ id: 'a' }), account({ id: 'b' }), account({ id: 'c' })]
    const kinds = [...rowStates(list, null, DEFAULT_SETTINGS, NOW).values()].map((s) => s.kind)
    expect(kinds).toEqual(['next', 'idle', 'idle'])
  })
})

describe('inUseId', () => {
  const list = [account({ id: 'a' }), account({ id: 'b' }), account({ id: 'x', provider: 'codex' })]
  it('uses the chat account or the first of the provider', () => {
    expect(inUseId(list, 'claude', { operator: 'claude', account: 'b' })).toBe('b')
    expect(inUseId(list, 'claude', { operator: 'claude' })).toBe('a')
    expect(inUseId(list, 'claude', { account: 'gone' })).toBe('a')
  })
  it('is none for another operator or no chat', () => {
    expect(inUseId(list, 'claude', { operator: 'codex' })).toBeNull()
    expect(inUseId(list, 'codex', { operator: 'codex' })).toBe('x')
    expect(inUseId(list, 'claude', null)).toBeNull()
  })
})

describe('newer', () => {
  it('compares versions by number', () => {
    expect(newer('0.99.2', '0.98.0')).toBe(true)
    expect(newer('0.100.0', '0.99.2')).toBe(true)
    expect(newer('2.4.1', '2.4.1')).toBe(false)
    expect(newer('2.4.0', '2.4.1')).toBe(false)
    expect(newer(null, '1.0.0')).toBe(false)
  })
})

describe('chipAccount', () => {
  const list = [account({ id: 'c1' }), account({ id: 'c2', label: 'Studio' }), account({ id: 'x1', provider: 'codex' }), account({ id: 'x2', provider: 'codex', loggedIn: false })]
  it('follows the open chat provider and its account', () => {
    expect(chipAccount(list, { operator: 'claude', account: 'c2' })?.id).toBe('c2')
    expect(chipAccount(list, { operator: 'codex', account: null })?.id).toBe('x1')
  })
  it('falls back to Claude Code with no chat or on Free', () => {
    expect(chipAccount(list, null)?.id).toBe('c1')
    expect(chipAccount(list, { operator: 'free', account: 'c2' })?.id).toBe('c1')
  })
  it('hides without a signed-in account', () => {
    expect(chipAccount([], null)).toBeNull()
    expect(chipAccount([account({ loggedIn: false })], null)).toBeNull()
    expect(chipAccount([account({ id: 'x2', provider: 'codex', loggedIn: false })], { operator: 'codex', account: null })).toBeNull()
  })
})

describe('dayBars', () => {
  it('scales to the biggest day and marks only the last as today', () => {
    const days = [
      { day: '2026-12-11', usd: 0 },
      { day: '2026-12-12', usd: 2 },
      { day: '2026-12-13', usd: 4 },
      { day: '2026-12-14', usd: 0.01 },
      { day: '2026-12-15', usd: 0 },
      { day: '2026-12-16', usd: 0 },
      { day: '2026-12-17', usd: 1 },
    ]
    const bars = dayBars(days)
    expect(bars.map((b) => b.percent)).toEqual([0, 50, 100, 4, 0, 0, 25])
    expect(bars[0].label).toBe('Fri')
    expect(bars[6]).toMatchObject({ label: 'Today', today: true })
    expect(bars.filter((b) => b.today)).toHaveLength(1)
  })
  it('is flat when nothing was spent', () => {
    expect(dayBars([{ day: '2026-12-17', usd: 0 }])[0].percent).toBe(0)
  })
})

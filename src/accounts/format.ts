import type { Settings } from '../settings/ipc'
import type { Account, UsageDay, Window } from './ipc'

export const FIVE_KEYS = ['five_hour', 'primary']
export const WEEK_KEYS = ['seven_day', 'secondary']

export function maskEmail(email: string | null): string {
  if (!email) return ''
  const at = email.lastIndexOf('@')
  if (at < 1) return email
  const local = email.slice(0, at)
  return `${local.slice(0, local.length > 2 ? 2 : 1)}•••${email.slice(at)}`
}

export const pickWindow = (account: Account, keys: string[]): Window | undefined => account.windows.find((w) => keys.includes(w.key))

const pad = (n: number) => String(n).padStart(2, '0')

export function clock(secs: number): string {
  const d = new Date(secs * 1000)
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`
}

export function leftText(resetsAt: number | null, now: number): string {
  if (resetsAt === null || resetsAt <= now) return ''
  const left = resetsAt - now
  if (left >= 86_400) return new Date(resetsAt * 1000).toLocaleDateString('en-US', { weekday: 'short' })
  const mins = Math.max(1, Math.ceil(left / 60))
  if (mins < 60) return `${mins}m`
  const h = Math.floor(mins / 60)
  const m = mins % 60
  return m === 0 ? `${h}h` : `${h}h ${pad(m)}m`
}

export type Bar = { percent: number; text: string; warn: boolean }

export function bar(window: Window | undefined, now: number): Bar {
  if (!window) return { percent: 0, text: '—', warn: false }
  const renewed = window.resetsAt !== null && window.resetsAt <= now
  const percent = renewed ? 0 : Math.max(0, Math.min(100, Math.round(window.percent)))
  const left = percent > 0 ? leftText(window.resetsAt, now) : ''
  return { percent, text: left ? `${percent}% · ${left}` : `${percent}%`, warn: percent >= 80 }
}

export function parsePercent(text: string): number | null {
  const match = /^\s*(\d{1,3})\s*%?\s*$/.exec(text)
  if (!match) return null
  const value = Number(match[1])
  return value >= 50 && value <= 100 ? value : null
}

function overWindow(account: Account, keys: string[], trigger: number, now: number): Window | null {
  return (
    account.windows.find((w) => keys.includes(w.key) && (w.resetsAt === null || w.resetsAt > now) && (w.blocked || w.percent >= trigger)) ?? null
  )
}

export function limitUntil(account: Account, settings: Settings, now: number): number | null | false {
  if (account.limitedUntil !== null && account.limitedUntil > now) return account.limitedUntil
  const hit = overWindow(account, FIVE_KEYS, settings.switchAt.fiveHour, now) ?? overWindow(account, WEEK_KEYS, settings.switchAt.weekly, now)
  return hit ? hit.resetsAt : false
}

export type RowState = { kind: 'signin' } | { kind: 'limit'; until: number | null } | { kind: 'use' } | { kind: 'next' } | { kind: 'idle' }

export function rowStates(accounts: Account[], inUse: string | null, settings: Settings, now: number): Map<string, RowState> {
  const states = new Map<string, RowState>()
  let nextTaken = false
  for (const account of accounts) {
    if (!account.loggedIn) {
      states.set(account.id, { kind: 'signin' })
      continue
    }
    const limited = limitUntil(account, settings, now)
    if (limited !== false) states.set(account.id, { kind: 'limit', until: limited })
    else if (account.id === inUse) states.set(account.id, { kind: 'use' })
    else if (!nextTaken) {
      nextTaken = true
      states.set(account.id, { kind: 'next' })
    } else states.set(account.id, { kind: 'idle' })
  }
  return states
}

export function stateText(state: RowState): string {
  switch (state.kind) {
    case 'signin':
      return 'Sign in'
    case 'limit':
      return state.until === null ? 'Limit' : `Limit · ${clock(state.until)}`
    case 'use':
      return 'In use'
    case 'next':
      return 'Next'
    default:
      return ''
  }
}

export function inUseId(accounts: Account[], provider: Account['provider'], chat: { operator?: string; account?: string | null } | null): string | null {
  if (!chat || (chat.operator ?? 'claude') !== provider) return null
  const own = accounts.filter((a) => a.provider === provider)
  if (chat.account && own.some((a) => a.id === chat.account)) return chat.account
  return own[0]?.id ?? null
}

const parts = (v: string) => v.split(/[.-]/).map((p) => (/^\d+$/.test(p) ? Number(p) : 0))

export function newer(latest: string | null, current: string | null): boolean {
  if (!latest || !current) return false
  const a = parts(latest)
  const b = parts(current)
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const d = (a[i] ?? 0) - (b[i] ?? 0)
    if (d !== 0) return d > 0
  }
  return false
}

export const PROVIDER_NAMES = { claude: 'Claude Code', codex: 'Codex' } as const

export const ACCOUNT_KINDS = { claude: 'Claude account', codex: 'ChatGPT account' } as const

export function chipAccount(accounts: Account[], chat: { operator?: string; account?: string | null } | null): Account | null {
  const provider: Account['provider'] = chat?.operator === 'codex' ? 'codex' : 'claude'
  const id = inUseId(accounts, provider, { operator: provider, account: chat?.operator === provider ? chat.account : null })
  const found = accounts.find((a) => a.id === id)
  return found?.loggedIn ? found : null
}

export const usd = (value: number): string => `$${value.toFixed(2)}`

export function dayBars(days: UsageDay[]): { label: string; percent: number; today: boolean }[] {
  const top = Math.max(...days.map((d) => d.usd), 0)
  return days.map((d, i) => {
    const [y, m, day] = d.day.split('-').map(Number)
    const today = i === days.length - 1
    return {
      label: today ? 'Today' : new Date(y, m - 1, day).toLocaleDateString('en-US', { weekday: 'short' }),
      percent: top > 0 && d.usd > 0 ? Math.max(4, Math.round((d.usd / top) * 100)) : 0,
      today,
    }
  })
}

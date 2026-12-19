import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { inTauri, sample } from '../lib/ipc'

export type Provider = 'claude' | 'codex'
export type Window = { key: string; label: string; percent: number; resetsAt: number | null; blocked: boolean }
export type Account = {
  id: string
  provider: Provider
  label: string
  email: string | null
  plan: string | null
  primary: boolean
  loggedIn: boolean
  windows: Window[]
  readAt: number
  limitedUntil: number | null
}
export type Cli = {
  provider: Provider
  installed: boolean
  version: string | null
  latest: string | null
  installCall: string
  updateCall: string | null
}
export type UsageDay = { day: string; usd: number }
export type Login = { title: string; line: string }
export type CliUpdated = { provider: Provider; from: string; to: string }

const inHours = (h: number) => Math.floor(Date.now() / 1000 + h * 3600)

const win = (key: string, label: string, percent: number, resetsAt: number | null): Window => ({ key, label, percent, resetsAt, blocked: percent >= 100 })

let fakeAccounts: Account[] = [
  { id: 'claude', provider: 'claude', label: 'Personal', email: 'maria@example.com', plan: 'Max', primary: true, loggedIn: true, readAt: 0, limitedUntil: null, windows: [win('five_hour', '5 hours', 82, inHours(1.2)), win('seven_day', 'Weekly', 41, inHours(60))] },
  { id: 'a1b2c3', provider: 'claude', label: 'Studio', email: 'studio@example.com', plan: 'Pro', primary: false, loggedIn: true, readAt: 0, limitedUntil: null, windows: [win('five_hour', '5 hours', 0, null), win('seven_day', 'Weekly', 18, inHours(100))] },
  { id: 'codex', provider: 'codex', label: 'Personal', email: 'maria@example.com', plan: 'Plus', primary: true, loggedIn: true, readAt: 0, limitedUntil: null, windows: [win('primary', '5 hours', 100, inHours(2.1)), win('secondary', 'Weekly', 63, inHours(70))] },
  { id: 'd4e5f6', provider: 'codex', label: 'Work', email: 'work@example.com', plan: 'Plus', primary: false, loggedIn: true, readAt: 0, limitedUntil: null, windows: [win('primary', '5 hours', 27, inHours(3.7)), win('secondary', 'Weekly', 9, inHours(70))] },
]

const fakeClis: Cli[] = [
  { provider: 'claude', installed: true, version: '2.4.1', latest: '2.4.1', installCall: 'irm https://claude.ai/install.ps1 | iex', updateCall: 'claude update' },
  { provider: 'codex', installed: true, version: '0.98.0', latest: '0.99.2', installCall: 'npm install -g @openai/codex', updateCall: 'npm i -g @openai/codex@latest' },
]

const listeners = new Set<(accounts: Account[]) => void>()
const publish = () => listeners.forEach((fn) => fn(structuredClone(fakeAccounts)))
const copy = () => structuredClone(fakeAccounts).map((a) => (sample('login') === 'out' ? { ...a, loggedIn: false, email: null, plan: null, windows: [] } : a))

const missing = (p: Provider) => [p, 'all'].includes(sample('cli') ?? '')

export const clisStatus = (): Promise<Cli[]> =>
  inTauri ? invoke('clis_status') : Promise.resolve(fakeClis.map((c) => (missing(c.provider) ? { ...c, installed: false, version: null, latest: null } : structuredClone(c))))

export const accountsList = (): Promise<Account[]> => (inTauri ? invoke('accounts_list') : Promise.resolve(copy()))

const fakeCost = [1.42, 2.6, 0.55, 0.38, 3.9, 3.1, 1.85]

const dayString = (d: Date) => [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-')

export function costDays(): Promise<UsageDay[]> {
  if (inTauri) return invoke('cost_days', { offsetMin: new Date().getTimezoneOffset() })
  const t = new Date()
  return Promise.resolve(fakeCost.map((usd, i) => ({ day: dayString(new Date(t.getFullYear(), t.getMonth(), t.getDate() - (6 - i))), usd })))
}

export const usageRead =(force: boolean): Promise<Account[]> => (inTauri ? invoke('usage_read', { force }) : Promise.resolve(copy()))

export function accountAdd(provider: Provider, label: string): Promise<string> {
  if (inTauri) return invoke('account_add', { provider, label })
  const id = Math.random().toString(16).slice(2, 8)
  fakeAccounts = [...fakeAccounts, { id, provider, label, email: null, plan: null, primary: false, loggedIn: false, windows: [], readAt: 0, limitedUntil: null }]
  publish()
  return Promise.resolve(id)
}

export const accountLogin = (id: string): Promise<Login> =>
  inTauri ? invoke('account_login', { id }) : Promise.resolve({ title: `Sign in · ${fakeAccounts.find((a) => a.id === id)?.label ?? ''}`, line: `echo sign in ${id}` })

export const accountMcpLogin = (id: string, server: string, title: string): Promise<Login> =>
  inTauri
    ? invoke('account_mcp_login', { id, server, title })
    : Promise.resolve({ title: `Sign in to ${title} · ${fakeAccounts.find((a) => a.id === id)?.label ?? ''}`, line: `echo mcp login ${server} for ${id}` })

export const accountMcpSignedIn = (id: string, server: string, project: string): Promise<boolean | null> =>
  inTauri ? invoke('account_mcp_signed_in', { id, server, project }) : Promise.resolve(server === 'plugin:figma:figma' || id === 'claude')

export function accountRename(id: string, label: string): Promise<Account[]> {
  if (inTauri) return invoke('account_rename', { id, label })
  fakeAccounts = fakeAccounts.map((a) => (a.id === id ? { ...a, label } : a))
  return Promise.resolve(copy())
}

export function accountRemove(id: string): Promise<Account[]> {
  if (inTauri) return invoke('account_remove', { id })
  fakeAccounts = fakeAccounts.filter((a) => a.id !== id || a.primary)
  return Promise.resolve(copy())
}

export function accountsReorder(provider: Provider, ids: string[]): Promise<Account[]> {
  if (inTauri) return invoke('accounts_reorder', { provider, ids })
  const own = ids.map((id) => fakeAccounts.find((a) => a.id === id)).filter((a): a is Account => !!a)
  const queue = [...own]
  fakeAccounts = fakeAccounts.map((a) => (a.provider === provider ? queue.shift()! : a))
  return Promise.resolve(copy())
}

export const onAccountsChanged = (handler: (accounts: Account[]) => void): Promise<() => void> => {
  if (inTauri) return listen<Account[]>('accounts:changed', (e) => handler(e.payload))
  listeners.add(handler)
  return Promise.resolve(() => void listeners.delete(handler))
}

export const onCliUpdated = (handler: (update: CliUpdated) => void): Promise<() => void> =>
  inTauri ? listen<CliUpdated>('cli:updated', (e) => handler(e.payload)) : Promise.resolve(() => {})

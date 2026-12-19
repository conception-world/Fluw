import { frame, setLayout } from '../frame/layout.svelte'
import { showPanel } from '../lib/layout'
import { closeSettings } from '../settings/store.svelte'
import { openTask } from '../terminal/terminals.svelte'
import { toast } from '../ui/toast.svelte'
import {
  accountAdd,
  accountRemove,
  accountRename,
  accountsList,
  accountsReorder,
  clisStatus,
  onAccountsChanged,
  onCliUpdated,
  usageRead,
  type Account,
  type Cli,
  type Provider,
} from './ipc'
import { PROVIDER_NAMES } from './format'
import { startSignIn } from './task.svelte'

export const accounts = $state<{ list: Account[]; clis: Cli[]; loaded: boolean }>({ list: [], clis: [], loaded: false })

const fail = (e: unknown) => toast(String(e))

export const accountCount = (): number => accounts.list.length

export const ofProvider = (provider: Provider): Account[] => accounts.list.filter((a) => a.provider === provider)

export async function refreshClis(): Promise<void> {
  try {
    accounts.clis = await clisStatus()
  } catch (e) {
    fail(e)
  }
}

export async function refreshAccounts(): Promise<void> {
  try {
    accounts.list = await accountsList()
    accounts.loaded = true
  } catch (e) {
    fail(e)
  }
}

export async function readUsage(force: boolean): Promise<void> {
  try {
    accounts.list = await usageRead(force)
    accounts.loaded = true
  } catch (e) {
    fail(e)
  }
}

export function runInTerminal(name: string, line: string, onEnd?: () => void): void {
  openTask(name, line, onEnd)
  closeSettings()
  setLayout(showPanel(frame.layout), { now: true })
}

export function afterTerminal(): void {
  void refreshClis()
  void readUsage(true)
}

export async function signIn(id: string, where?: string): Promise<void> {
  const provider = accounts.list.find((a) => a.id === id)?.provider
  if (!provider) return
  try {
    await startSignIn(provider, id, where ?? `settings:${provider}`, afterTerminal)
  } catch (e) {
    fail(e)
  }
}

export async function addAccount(provider: Provider, label: string): Promise<boolean> {
  try {
    const id = await accountAdd(provider, label)
    await refreshAccounts()
    await signIn(id)
    return true
  } catch (e) {
    fail(e)
    return false
  }
}

export async function renameAccount(id: string, label: string): Promise<boolean> {
  try {
    accounts.list = await accountRename(id, label)
    return true
  } catch (e) {
    fail(e)
    return false
  }
}

export async function removeAccount(id: string): Promise<void> {
  try {
    accounts.list = await accountRemove(id)
  } catch (e) {
    fail(e)
  }
}

export async function moveAccount(provider: Provider, ids: string[]): Promise<void> {
  const before = accounts.list
  const own = ids.map((id) => before.find((a) => a.id === id)).filter((a): a is Account => !!a)
  const queue = [...own]
  accounts.list = before.map((a) => (a.provider === provider ? (queue.shift() ?? a) : a))
  try {
    accounts.list = await accountsReorder(provider, ids)
  } catch (e) {
    accounts.list = before
    fail(e)
  }
}

export function watchAccounts(): () => void {
  let stopped = false
  const offs: Array<() => void> = []
  const keep = (off: () => void) => (stopped ? off() : offs.push(off))
  void refreshAccounts()
  void refreshClis()
  void onAccountsChanged((list) => (accounts.list = list)).then(keep)
  void onCliUpdated((u) => {
    toast(`${PROVIDER_NAMES[u.provider]} updated to ${u.to}`)
    void refreshClis()
  }).then(keep)
  return () => {
    stopped = true
    offs.forEach((off) => off())
  }
}

import type { Account, Cli, Provider } from '../accounts/ipc'
import { PROVIDER_NAMES } from '../accounts/format'
import { agentStep, type SetupAction } from '../home/setup'

export type Gate = { provider: Provider; title: string; text: string; action?: SetupAction }

type Chat = { operator?: 'claude' | 'codex' | 'free'; auto?: unknown } | null

export function agentGate(chat: Chat, clis: Cli[], accounts: Account[]): Gate | null {
  if (!clis.length) return null
  const cli = (p: Provider) => clis.find((c) => c.provider === p)
  const signedIn = (p: Provider) => accounts.some((a) => a.provider === p && a.loggedIn)
  const ready = (p: Provider) => !!cli(p)?.installed && signedIn(p)
  const operator = chat?.operator ?? 'claude'
  if (chat?.auto && (ready('claude') || ready('codex'))) return null
  const provider: Provider = operator === 'codex' ? 'codex' : 'claude'
  const found = cli(provider)
  if (!found) return null
  const name = PROVIDER_NAMES[provider]
  if (operator === 'free') {
    if (found.installed) return null
    const step = agentStep({ installed: false, signedIn: false, canInstall: !!found.installCall }, provider)
    return { provider, title: `${name} isn't installed`, text: 'Free models run through Claude Code. Install it to use them', action: step.action }
  }
  if (ready(provider)) return null
  const step = agentStep({ installed: found.installed, signedIn: false, canInstall: !!found.installCall }, provider)
  const other: Provider = provider === 'claude' ? 'codex' : 'claude'
  const tip = ready(other) ? `. ${PROVIDER_NAMES[other]} is ready: pick it in the agent menu below` : ''
  return { provider, title: `${name} isn't ${found.installed ? 'signed in' : 'installed'}`, text: `${step.text}${tip}`, action: step.action }
}

export function startGates(clis: Cli[], accounts: Account[]): Gate[] {
  const gates = (['claude', 'codex'] as const).map((operator) => agentGate({ operator }, clis, accounts))
  return gates.every(Boolean) ? (gates as Gate[]) : []
}

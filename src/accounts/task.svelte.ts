import { soloTab, type TermTab } from '../terminal/terminals.svelte'
import { accountLogin, accountsList, clisStatus, type Cli, type Provider } from './ipc'
import { ACCOUNT_KINDS, PROVIDER_NAMES } from './format'

export type TaskKind = 'install' | 'signin'

export type AgentTask = { provider: Provider; kind: TaskKind; account: string; where: string; tab: TermTab; onEnd?: () => void }

export const agentTask = $state<{ current: AgentTask | null }>({ current: null })

function begin(task: AgentTask) {
  endTask()
  agentTask.current = task
}

export function endTask(): void {
  const task = agentTask.current
  if (!task) return
  agentTask.current = null
  task.onEnd?.()
}

export async function startSignIn(provider: Provider, account: string, where: string, onEnd?: () => void): Promise<void> {
  const login = await accountLogin(account)
  begin({ provider, kind: 'signin', account, where, tab: soloTab(login.title, login.line), onEnd })
}

export function startInstall(cli: Cli, where: string, onEnd?: () => void): void {
  begin({ provider: cli.provider, kind: 'install', account: '', where, tab: soloTab(`Install ${PROVIDER_NAMES[cli.provider]}`, cli.installCall), onEnd })
}

export function taskCopy(kind: TaskKind, provider: Provider): { title: string; text: string } {
  const name = PROVIDER_NAMES[provider]
  return kind === 'install'
    ? { title: `Install ${name}`, text: "Running the official installer. This closes by itself when it's done, then you sign in" }
    : { title: `Sign in to ${name}`, text: `Your browser opens so you can sign in with your ${ACCOUNT_KINDS[provider]}. Finish there and come back; this closes by itself. No browser? Click the link below${provider === 'claude' ? '. If the page gives you a code, paste it below and press Enter' : ''}` }
}

export async function taskDone(task: AgentTask): Promise<boolean> {
  if (task.kind === 'install') return (await clisStatus()).some((c) => c.provider === task.provider && c.installed)
  return (await accountsList()).some((a) => a.id === task.account && a.loggedIn)
}

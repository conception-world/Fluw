import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'
import type { ChatMeta } from '../chat/types'
import { freeKeys, freeStatus } from '../free/ipc'
import type { Agent } from './auto'
import type { Role } from './roles'

const proj = project ?? ''

export type RoleList = { roles: Role[]; problems: string[] }

const SAMPLE_ROLES: RoleList = {
  roles: [
    { name: 'tester', description: 'Writes and runs tests', from: '.fluw/agents/tester.md', operator: 'codex', model: null, body: 'You write tests.' },
    { name: 'reviewer', description: 'Reviews diffs for bugs', from: '.claude/agents/reviewer.md', operator: null, model: 'opus', body: 'You review.' },
  ],
  problems: [],
}

export const autoRules = (): Promise<string | null> => (inTauri ? invoke('auto_rules', { project: proj }) : Promise.resolve(null))

export const autoRulesCreate = (): Promise<string> => (inTauri ? invoke('auto_rules_create', { project: proj }) : Promise.resolve('.fluw/auto.md'))

export const roleList = (): Promise<RoleList> => (inTauri ? invoke('role_list', { project: proj }) : Promise.resolve(SAMPLE_ROLES))

export const chatSetAuto = (id: string, auto: { rule: string; reason: string } | null): Promise<ChatMeta | null> =>
  inTauri ? invoke('chat_set_auto', { project: proj, id, auto }) : Promise.resolve(null)

export const chatSetOperator = (id: string, operator: Agent, model: string | null, effort: string | null): Promise<ChatMeta | null> =>
  inTauri ? invoke('chat_set_operator', { project: proj, id, operator, model, effort }) : Promise.resolve(null)

export async function installedAgents(): Promise<Agent[]> {
  const all: Agent[] = ['claude', 'codex', 'free']
  if (!inTauri) return all
  const codex = await invoke<{ provider: string; installed: boolean }[]>('clis_status')
    .then((clis) => clis.find((c) => c.provider === 'codex')?.installed !== false)
    .catch(() => true)
  const free = await freeStatus()
    .then(async (status) => status.phase.kind === 'running' && (await freeKeys()).length > 0)
    .catch(() => false)
  return all.filter((a) => (a === 'codex' ? codex : a === 'free' ? free : true))
}

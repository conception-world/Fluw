import { onFsChanged } from '../files/fs'
import { onFreeChanged } from '../free/ipc'
import { toast } from '../ui/toast.svelte'
import type { ChatMeta } from '../chat/types'
import { BUILT_IN, parseRules, pick, touchesAuto, type Agent, type AutoPick, type Rules } from './auto'
import { autoRules, chatSetAuto, chatSetOperator, installedAgents, roleList } from './ipc'
import { introduced, mentionedRole, roleOperator, withRole, type Role } from './roles'

export const auto = $state<{
  rules: Rules
  custom: boolean
  roles: Role[]
  roleProblems: string[]
  installed: Agent[]
  draft: string
  on: Record<string, boolean>
  forced: Record<string, AutoPick>
}>({ rules: BUILT_IN, custom: false, roles: [], roleProblems: [], installed: ['claude', 'codex', 'free'], draft: '', on: {}, forced: {} })

export const isAuto = (meta: ChatMeta) => auto.on[meta.id] ?? meta.auto !== null

export async function loadRules(): Promise<void> {
  const text = await autoRules()
  auto.custom = text !== null
  auto.rules = text === null ? BUILT_IN : parseRules(text)
}

export async function loadRoles(): Promise<void> {
  const list = await roleList()
  auto.roles = list.roles
  auto.roleProblems = list.problems
}

export function watchAuto(): () => void {
  const fail = (e: unknown) => toast(String(e))
  void loadRules().catch(fail)
  void loadRoles().catch(fail)
  const refresh = () => void installedAgents().then((a) => (auto.installed = a))
  refresh()
  let offFree: (() => void) | undefined
  void onFreeChanged(refresh).then((fn) => (gone ? fn() : (offFree = fn)))
  let off: (() => void) | undefined
  let gone = false
  void onFsChanged((paths) => {
    if (touchesAuto(paths)) void loadRules().catch(fail)
    if (paths.some((p) => /^\.(fluw|claude)\/agents(\/|$)/i.test(p))) void loadRoles().catch(fail)
  }).then((fn) => (gone ? fn() : (off = fn)))
  return () => {
    gone = true
    off?.()
    offFree?.()
  }
}

export async function applyPick(id: string, p: AutoPick): Promise<void> {
  await chatSetOperator(id, p.operator, p.model, p.effort)
  await chatSetAuto(id, { rule: p.rule, reason: p.reason })
}

export async function chooseAuto(id: string, preview: AutoPick): Promise<void> {
  auto.on[id] = true
  await chatSetAuto(id, { rule: preview.rule, reason: preview.reason })
}

export async function chooseManual(id: string): Promise<void> {
  auto.on[id] = false
  delete auto.forced[id]
  await chatSetAuto(id, null)
}

export const sameAs = (meta: { operator: string; model: string; effort: string }, p: Pick<AutoPick, 'operator' | 'model' | 'effort'>) =>
  meta.operator === p.operator && meta.model === (p.model ?? '') && meta.effort === (p.effort ?? '')

export async function prepare(meta: ChatMeta, text: string, image: boolean, earlier: string[]): Promise<string> {
  const role = auto.roles.find((r) => r.name === mentionedRole(text, auto.roles.map((x) => x.name)))
  if (role) {
    const operator = roleOperator(role, meta.operator)
    if (operator !== meta.operator || (role.model && role.model !== meta.model)) await chatSetOperator(meta.id, operator, role.model, null)
    if (isAuto(meta)) await chatSetAuto(meta.id, { rule: 'Role', reason: `Role @${role.name}` })
    return withRole(role, text, operator, !introduced(role, earlier))
  }
  if (!isAuto(meta)) return text
  await loadRules().catch(() => {})
  const chosen = auto.forced[meta.id] ?? pick(text, auto.rules, auto.installed, image)
  delete auto.forced[meta.id]
  if (!sameAs(meta, chosen)) await chatSetOperator(meta.id, chosen.operator, chosen.model, chosen.effort)
  await chatSetAuto(meta.id, { rule: chosen.rule, reason: chosen.reason })
  return text
}

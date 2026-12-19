import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'
import { SAMPLE_CHATS } from './sample'
import type { ChatMeta, Model } from './types'

export type OperatorId = ChatMeta['operator']
export type OperatorItem = { id: OperatorId; label: string; disabled: boolean; hint: string }
export type CodexModel = { id: string; label: string; efforts: string[] }

const proj = project ?? ''

const SAMPLE_CODEX_MODELS: CodexModel[] = [
  { id: 'gpt-falso-sol', label: 'Sol', efforts: ['low', 'medium', 'high'] },
  { id: 'gpt-falso-astra', label: 'Astra', efforts: ['minimal', 'low', 'medium', 'high', 'xhigh'] },
]

export const OPERATORS: { id: OperatorId; label: string }[] = [
  { id: 'claude', label: 'Claude Code' },
  { id: 'codex', label: 'Codex' },
  { id: 'free', label: 'Free' },
]

export const operatorLabel = (id: OperatorId): string => OPERATORS.find((o) => o.id === id)?.label ?? id

export function operatorItems(installed: Record<string, boolean>): OperatorItem[] {
  return OPERATORS.map((o) => {
    const missing = installed[o.id === 'free' ? 'claude' : o.id] === false
    const hint = missing ? `${o.id === 'free' ? 'Claude Code' : o.label} isn't installed` : o.id === 'free' ? 'Free models through the built-in router' : ''
    return { ...o, disabled: missing, hint }
  })
}

export const toModels = (list: CodexModel[]): Model[] => list.map((m) => ({ value: m.id, displayName: m.label, description: '', efforts: m.efforts }))

export const modelsOf = (operator: OperatorId, claude: Model[], codex: Model[]): Model[] => (operator === 'codex' ? codex : claude)

export const effortsOf = (operator: OperatorId, model: string, models: Model[], fallback: string[]): string[] => {
  if (operator !== 'codex') return models.find((m) => m.value === model)?.efforts ?? fallback
  return (models.find((m) => m.value === model) ?? models[0])?.efforts ?? []
}

export const operatorTip = (id: OperatorId): string => `Operator: ${operatorLabel(id)}`

export async function installedClis(): Promise<Record<string, boolean>> {
  if (!inTauri) return { claude: true, codex: true }
  try {
    const list = await invoke<{ provider: string; installed: boolean }[]>('clis_status')
    return Object.fromEntries(list.map((c) => [c.provider, c.installed]))
  } catch {
    return {}
  }
}

export const codexModels = async (id: string): Promise<Model[]> =>
  toModels(inTauri ? await invoke<CodexModel[]>('codex_models', { project: proj, id }) : SAMPLE_CODEX_MODELS)

export const chatSetOperator = (id: string, operator: OperatorId, model: string | null, effort: string | null): Promise<ChatMeta> =>
  inTauri
    ? invoke('chat_set_operator', { project: proj, id, operator, model, effort })
    : Promise.resolve({ ...(SAMPLE_CHATS.find((c) => c.id === id) ?? SAMPLE_CHATS[0]), operator })

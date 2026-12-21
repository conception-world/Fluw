import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { inTauri, sample } from '../lib/ipc'

export type FreeKey = { id: string; platform: string; label: string; masked: string; used: string }
export type FreePhase =
  | { kind: 'stopped' }
  | { kind: 'starting' }
  | { kind: 'running'; requestsToday: number; fallbacksToday: number }
  | { kind: 'noNode' }
  | { kind: 'missing' }
  | { kind: 'crashed'; message: string }
export type FreeStatus = { phase: FreePhase; version: string; catalog: number; hasKeys: boolean }
export type FreeProvider = { platform: string; name: string; url: string; free: string; fields: string[] }
export type FreeModel = { id: string; name: string; available: boolean; platforms: string[] }

const SAMPLE_PHASES: Record<string, FreePhase> = {
  noNode: { kind: 'noNode' },
  missing: { kind: 'missing' },
  starting: { kind: 'starting' },
  crashed: { kind: 'crashed', message: 'fatal: cannot start' },
}

let status: FreeStatus = {
  phase: SAMPLE_PHASES[sample('free') ?? ''] ?? { kind: 'running', requestsToday: 1204, fallbacksToday: 3 },
  version: '0.16.75',
  catalog: 0,
  hasKeys: true,
}

const KEY = ['API key']
const PROVIDERS: FreeProvider[] = [
  { platform: 'google', name: 'Google AI Studio', url: 'https://aistudio.google.com/apikey', free: 'Gemini Flash and Flash-Lite models. Pro models are paid', fields: KEY },
  { platform: 'nvidia', name: 'NVIDIA NIM', url: 'https://build.nvidia.com/settings/api-keys', free: 'Hosted models with a rate limit of about 40 requests a minute', fields: KEY },
  { platform: 'openrouter', name: 'OpenRouter', url: 'https://openrouter.ai/settings/keys', free: 'Models marked free: 50 requests a day, or 1,000 after a $10 top-up', fields: KEY },
  { platform: 'cloudflare', name: 'Cloudflare Workers AI', url: 'https://developers.cloudflare.com/workers-ai/get-started/rest-api/', free: '10,000 neurons a day, reset at 00:00 UTC. The token needs Workers AI Read and Edit', fields: ['Account ID', 'API token'] },
  { platform: 'groq', name: 'Groq', url: 'https://console.groq.com/keys', free: 'Free plan with a rate limit for each model', fields: KEY },
]

let keys: FreeKey[] = [
  { id: '1', platform: 'groq', label: '', masked: 'gsk_•••••••Qm4', used: '41k / 500k tokens this month' },
  { id: '2', platform: 'openrouter', label: '', masked: 'sk-o•••••••a9c', used: '12 / 50 requests this month' },
  { id: '3', platform: 'nvidia', label: '', masked: 'nvap•••••••2f1', used: '310 requests this month' },
  { id: '4', platform: 'google', label: '', masked: 'AIza•••••••kP0', used: '88 / 1500 requests this month' },
]

const MODELS: FreeModel[] = [
  { id: 'command-a-03-2025', name: 'Command A', available: false, platforms: ['Cohere'] },
  { id: 'deepseek-v4-flash', name: 'DeepSeek V4 Flash', available: true, platforms: ['NVIDIA NIM'] },
  { id: 'deepseek-v4-pro', name: 'DeepSeek V4 Pro', available: true, platforms: ['NVIDIA NIM'] },
  { id: 'gemini-3.5-flash', name: 'Gemini 3.5 Flash', available: true, platforms: ['Google AI Studio'] },
  { id: 'gemma-4-31b-it', name: 'Gemma 4 31B', available: true, platforms: ['Google AI Studio', 'OpenRouter'] },
  { id: 'glm-4.7-flash', name: 'GLM 4.7 Flash', available: false, platforms: ['Zhipu AI', 'Cloudflare Workers AI'] },
  { id: 'gpt-oss-120b', name: 'GPT-OSS 120B', available: true, platforms: ['Groq', 'OpenRouter', 'Cloudflare Workers AI'] },
  { id: 'kimi-k2.6', name: 'Kimi K2.6', available: true, platforms: ['NVIDIA NIM', 'OpenRouter', 'Cloudflare Workers AI'] },
  { id: 'llama-3.3-70b', name: 'Llama 3.3 70B', available: true, platforms: ['Groq', 'NVIDIA NIM', 'OpenRouter'] },
  { id: 'minimax-m2.7', name: 'MiniMax M2.7', available: true, platforms: ['NVIDIA NIM'] },
  { id: 'nemotron-3-super-120b', name: 'Nemotron 3 Super 120B', available: true, platforms: ['NVIDIA NIM', 'OpenRouter'] },
  { id: 'qwen3-coder-480b', name: 'Qwen3 Coder 480B', available: true, platforms: ['NVIDIA NIM', 'OpenRouter'] },
]

const settled = <T>(value: T) => Promise.resolve(value)

export const freeStatus = (): Promise<FreeStatus> => (inTauri ? invoke('free_status') : settled(status))
export const freeWake = (): Promise<FreeStatus> => (inTauri ? invoke('free_wake') : settled(status))
export const routerUsable = (s: FreeStatus): boolean => s.hasKeys && ['running', 'starting', 'stopped'].includes(s.phase.kind)
export const freeRestart = (): Promise<FreeStatus> => (inTauri ? invoke('free_restart') : settled(status))
export const freeProviders = (): Promise<FreeProvider[]> => (inTauri ? invoke('free_providers') : settled(PROVIDERS))
export const freeKeys = (): Promise<FreeKey[]> => (inTauri ? invoke('free_keys') : settled(keys))
export const freeModels = (): Promise<FreeModel[]> => (inTauri ? invoke('free_models') : settled(MODELS))

export const freeKeyAdd = (platform: string, key: string, label: string): Promise<FreeKey[]> => {
  if (inTauri) return invoke('free_key_add', { platform, key, label })
  const tail = key.slice(-3)
  keys = [...keys, { id: String(Date.now()), platform, label, masked: `${key.slice(0, 4)}•••••••${tail}`, used: '0 requests this month' }]
  return settled(keys)
}

export const freeKeyRemove = (id: string): Promise<FreeKey[]> => {
  if (inTauri) return invoke('free_key_remove', { id })
  keys = keys.filter((k) => k.id !== id)
  return settled(keys)
}

export const onFreeChanged = (handler: (status: FreeStatus) => void): Promise<() => void> =>
  inTauri ? listen<FreeStatus>('free:changed', (e) => handler(e.payload)) : settled(() => {})

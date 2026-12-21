import { MODE_LABEL } from './reduce'
import type { AgentRun, BackgroundTask, Command, Mode, Model } from './types'

export const MODES: Mode[] = ['default', 'acceptEdits', 'plan', 'auto']
export const DEFAULT_EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max']

export const nextMode = (mode: Mode): Mode => MODES[(MODES.indexOf(mode) + 1) % MODES.length]

export function effortsFor(model: string, models: Model[]): string[] {
  const found = models.find((m) => m.value === model)
  return found?.efforts ?? DEFAULT_EFFORTS
}

export const capitalize = (s: string): string => s.charAt(0).toUpperCase() + s.slice(1)

export const effortTip = (effort: string): string => `Effort: ${effort ? capitalize(effort) : 'Default'}`
export const modeTip = (mode: Mode): string => `Mode: ${MODE_LABEL[mode]}`
export const CODEX_LOCK_TIP = 'Place lock works with Claude Code only'

export const lockTip = (place: number | null, free: boolean, operator = 'claude'): string | null =>
  place === null ? null : operator === 'codex' ? CODEX_LOCK_TIP : free ? 'Studio unlocked' : `Studio locked to place ${place}`

export const UNLOCK_WARNING = "The agent will be able to change any place open in Studio, including another game's. Unlock?"

export const modelTip = (label: string): string => `Model: ${label}`

export function applySuggestion(text: string, from: number, caret: number, insert: string): { text: string; caret: number } {
  const tail = text.slice(caret)
  const head = `${text.slice(0, from)}${insert}${/^\s/.test(tail) ? '' : ' '}`
  return { text: head + tail, caret: head.length }
}

export type SuggestItem = { name: string; description: string; hint?: string; role?: boolean }

export function commandItems(commands: Command[]): SuggestItem[] {
  const items = commands.map((c) => ({ name: c.name, description: c.description, hint: c.hint }))
  if (!items.some((i) => i.name === 'remote')) items.push({ name: 'remote', description: 'Toggle remote control', hint: '' })
  return items
}

export const queuedLabel = (text: string, attachments: number): string => {
  const line = text.replace(/\s+/g, ' ').trim()
  return line || `${attachments} attachment${attachments === 1 ? '' : 's'}`
}

export const contextShare = (tokens: number, window: number): number | null =>
  tokens > 0 && window > 0 ? Math.min(1, tokens / window) : null

export const contextLevel = (share: number): 'ok' | 'warn' | 'bad' => (share >= 0.95 ? 'bad' : share >= 0.8 ? 'warn' : 'ok')

const k = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : String(n))

export function contextTip(tokens: number, window: number): string {
  return `Context: ${Math.round((100 * tokens) / window)}% · ${k(tokens)} of ${k(window)} tokens`
}

export function shortPaths(text: string, root: string): string {
  const r = root.replace(/\\/g, '/').replace(/\/$/, '')
  const t = text.replace(/\\/g, '/')
  if (!r) return t
  const at = t.toLowerCase().indexOf(r.toLowerCase() + '/')
  return at < 0 ? t : t.slice(0, at) + t.slice(at + r.length + 1)
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`

export const agentMeta = (a: AgentRun): string =>
  [a.tools ? plural(a.tools, 'tool use') : '', a.tokens ? `${k(a.tokens)} tokens` : '', a.background ? 'Background' : ''].filter(Boolean).join(' · ')

export const tasksTip = (tasks: BackgroundTask[]): string =>
  `${tasks.length} background ${tasks.length === 1 ? 'task' : 'tasks'}: ${tasks.map((t) => t.description || t.type).join(' · ')}`

export type SendButton = { kind: 'send' | 'stop' | 'queue'; tip: string }

export const sendButton = (moon: boolean, running: boolean, start: string): SendButton =>
  moon ? { kind: 'queue', tip: `Run tonight at ${start}` } : running ? { kind: 'stop', tip: 'Stop' } : { kind: 'send', tip: 'Send' }

export function warmGate(every: number): (id: string, now?: number) => boolean {
  const last = new Map<string, number>()
  return (id, now = Date.now()) => {
    const at = last.get(id)
    if (at !== undefined && now - at < every) return false
    last.set(id, now)
    return true
  }
}

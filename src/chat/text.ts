import MarkdownIt from 'markdown-it'
import { resolveRelative } from '../lib/relative'
import type { Account } from '../accounts/ipc'
import type { ChatMeta, Model } from './types'

function build(doc: boolean) {
  const md = new MarkdownIt({ html: false, linkify: true, breaks: false })

  md.renderer.rules.fence = (tokens, idx) => {
    const t = tokens[idx]
    const lang = md.utils.escapeHtml(t.info.trim().split(/\s+/)[0] ?? '')
    return `<pre class="code" data-lang="${lang}"><button type="button" class="copy">Copy</button><code>${md.utils.escapeHtml(t.content)}</code></pre>\n`
  }
  md.renderer.rules.code_block = (tokens, idx) =>
    `<pre class="code" data-lang=""><button type="button" class="copy">Copy</button><code>${md.utils.escapeHtml(tokens[idx].content)}</code></pre>\n`

  const defaultLink = md.renderer.rules.link_open ?? ((t, i, o, _e, self) => self.renderToken(t, i, o))
  md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
    tokens[idx].attrSet('target', '_blank')
    tokens[idx].attrSet('rel', 'noopener noreferrer')
    return defaultLink(tokens, idx, options, env, self)
  }

  const defaultImage = md.renderer.rules.image ?? ((t, i, o, _e, self) => self.renderToken(t, i, o))
  md.renderer.rules.image = (tokens, idx, options, env, self) => {
    const src = String(tokens[idx].attrGet('src') ?? '')
    if (/^data:image\//i.test(src)) return defaultImage(tokens, idx, options, env, self)
    const label = md.utils.escapeHtml(tokens[idx].content || src)
    const local = doc ? resolveRelative((env as { base?: string }).base ?? '', src) : null
    if (local) return `<img data-path="${md.utils.escapeHtml(local)}" alt="${label}">`
    return `<a href="${md.utils.escapeHtml(src)}" target="_blank" rel="noopener noreferrer">${label}</a>`
  }
  return md
}

const md = build(false)
const docMd = build(true)

export const markdown = (src: string): string => md.render(src)
export const markdownDoc = (src: string, base: string): string => docMd.render(src, { base })
export const inline = (src: string): string => md.renderInline(src)

export type Token = { text: string; cls?: 'kw' | 'fn' | 'bi' | 'str' | 'cm' | 'num' }

const KEYWORDS = new Set(
  'and break do else elseif end false for function if in local nil not or repeat return then true until while continue export type typeof'.split(' '),
)
const BUILTINS = new Set(
  'game workspace script math string table task Vector3 CFrame Color3 UDim2 Instance Enum print warn error require pcall typeof tostring tonumber ipairs pairs'.split(' '),
)
const LUAU = /(--.*$)|("(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?|`(?:\\.|[^`\\])*`?)|(0x[0-9a-f]+|\d+\.?\d*(?:e[+-]?\d+)?)|([A-Za-z_]\w*(?=\s*\())|([A-Za-z_]\w*)/gi

export function luau(line: string): Token[] {
  const out: Token[] = []
  let last = 0
  const plain = (to: number) => {
    if (to > last) out.push({ text: line.slice(last, to) })
  }
  for (const m of line.matchAll(LUAU)) {
    const idx = m.index
    const word = m[5]
    let cls: Token['cls']
    if (m[1]) cls = 'cm'
    else if (m[2]) cls = 'str'
    else if (m[3]) cls = 'num'
    else if (m[4]) cls = KEYWORDS.has(m[4]) ? 'kw' : BUILTINS.has(m[4]) ? 'bi' : 'fn'
    else if (KEYWORDS.has(word)) cls = 'kw'
    else if (BUILTINS.has(word)) cls = 'bi'
    if (!cls) continue
    plain(idx)
    out.push({ text: m[0], cls })
    last = idx + m[0].length
  }
  plain(line.length)
  return out
}

export const isLuau = (path: string) => /\.luau?$/i.test(path)

export function contextLabel(tokens: number, window: number): string | null {
  if (window <= 0) return null
  return `${Math.min(100, Math.round((100 * tokens) / window))}% context`
}

const KNOWN_MODELS: Record<string, string> = {
  'claude-opus-5-5': 'Opus 5.5',
  'claude-sonnet-5-5': 'Sonnet 5.5',
  'claude-haiku-5-5': 'Haiku 5.5',
  'claude-fable-5-2': 'Fable 5.2',
}

export function modelLabel(id: string, models: Model[]): string {
  if (!id) return 'Default'
  return models.find((m) => m.value === id)?.displayName ?? KNOWN_MODELS[id] ?? id
}

const DAY = new Intl.DateTimeFormat('en-US', { weekday: 'short', month: 'short', day: 'numeric' })
const dayKey = (ms: number) => {
  const d = new Date(ms)
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
}

export function dayLabel(ms: number, now: number): string {
  const a = new Date(dayKey(ms))
  const b = new Date(dayKey(now))
  const diff = Math.round((b.getTime() - a.getTime()) / 86400000)
  if (diff === 0) return 'Today'
  if (diff === 1) return 'Yesterday'
  return DAY.format(ms)
}

export function statusLabel(c: ChatMeta, started: boolean): string {
  if (c.status === 'running') return 'Working'
  if (c.status === 'waiting') return 'Waiting for you'
  if (c.status === 'error') return 'Stopped with an error'
  return started ? 'Done' : ''
}

export const metaLine = (c: ChatMeta, models: Model[]): string =>
  [modelLabel(c.activeModel || c.model, models), (c.contextTokens > 0 ? contextLabel(c.contextTokens, c.contextWindow) : null)].filter(Boolean).join(' · ')

export const accountLabel = (c: ChatMeta, accounts: Account[]): string => {
  if (c.fallback || c.operator === 'free') return ''
  const own = accounts.filter((a) => a.provider === c.operator)
  if (own.length < 2) return ''
  return (own.find((a) => a.id === c.account) ?? own[0]).label
}

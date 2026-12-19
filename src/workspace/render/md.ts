import MarkdownIt from 'markdown-it'
import { luau } from '../../chat/text'

export type RenderHost = { image(target: string): string | null; exists(target: string): boolean }

type Env = { host: RenderHost; readonly?: boolean }
type StateInline = Parameters<Parameters<InstanceType<typeof MarkdownIt>['inline']['ruler']['push']>[1]>[0]
type StateCore = Parameters<Parameters<InstanceType<typeof MarkdownIt>['core']['ruler']['push']>[1]>[0]

const ALIASES: Record<string, string> = {
  summary: 'abstract', tldr: 'abstract', hint: 'tip', important: 'tip', check: 'success', done: 'success',
  help: 'question', faq: 'question', caution: 'warning', attention: 'warning', fail: 'failure', missing: 'failure',
  error: 'danger', cite: 'quote',
}
const TYPES = new Set(['note', 'info', 'tip', 'success', 'question', 'warning', 'danger', 'bug', 'example', 'quote', 'todo', 'abstract', 'failure'])
const ICON_OF: Record<string, string> = {
  note: 'pencil', abstract: 'info', info: 'info', todo: 'info', example: 'info', quote: 'info',
  tip: 'check', success: 'check', question: 'help', warning: 'alert', danger: 'zap', bug: 'zap', failure: 'zap',
}
const ICONS: Record<string, string> = {
  pencil: '<path d="M21.2 6.8a1 1 0 0 0-4-4L3.8 16.2a2 2 0 0 0-.5.8l-1.3 4.4a.5.5 0 0 0 .6.6l4.4-1.3a2 2 0 0 0 .8-.5z"/>',
  info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  help: '<circle cx="12" cy="12" r="10"/><path d="M9.1 9a3 3 0 0 1 5.8 1c0 2-3 3-3 3M12 17h.01"/>',
  alert: '<path d="m21.7 18-8-14a2 2 0 0 0-3.4 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.7-3Z"/><path d="M12 9v4M12 17h.01"/>',
  zap: '<path d="M13 2 3 14h9l-1 8 10-12h-9z"/>',
}
const IMAGE = /\.(png|jpe?g|gif|webp|bmp|svg)$/i
const CALLOUT = /^\[!([\w-]+)\]([+-])?[ \t]*([^\n]*)/
const TASK = /^\[([ xX])\][ \t]+/

const md = new MarkdownIt({ html: false, linkify: true, breaks: false })
const esc = md.utils.escapeHtml

md.validateLink = (url) => {
  const u = url.trim()
  if (/^(https?|mailto):/i.test(u)) return true
  return !u.startsWith('//') && !/^[a-z][a-z0-9+.-]*:/i.test(u)
}

const icon = (type: string) => `<svg class="callout-icon" viewBox="0 0 24 24" aria-hidden="true">${ICONS[ICON_OF[type]]}</svg>`

function highlight(lang: string, code: string): string {
  if (lang !== 'lua' && lang !== 'luau') return esc(code)
  return code
    .split('\n')
    .map((line) => luau(line).map((t) => (t.cls ? `<span class="${t.cls}">${esc(t.text)}</span>` : esc(t.text))).join(''))
    .join('\n')
}

md.renderer.rules.fence = (tokens, idx) => {
  const t = tokens[idx]
  const lang = (t.info.trim().split(/\s+/)[0] ?? '').toLowerCase()
  return `<pre class="code" data-lang="${esc(lang)}"><code>${highlight(lang, t.content)}</code></pre>\n`
}
md.renderer.rules.code_block = (tokens, idx) => `<pre class="code" data-lang=""><code>${esc(tokens[idx].content)}</code></pre>\n`

md.renderer.rules.link_open = (tokens, idx, _o, env: unknown) => {
  const href = String(tokens[idx].attrGet('href') ?? '')
  if (/^https?:/i.test(href)) return `<a data-href="${esc(href)}" tabindex="0" role="link">`
  if (/^(mailto:|#)/i.test(href)) return '<a>'
  const target = decode(href)
  const missing = (env as Env).host.exists(bare(target)) ? '' : ' class="missing"'
  return `<a${missing} data-wikilink="${esc(target)}" tabindex="0" role="link">`
}

md.renderer.rules.image = (tokens, idx, _o, env: unknown) => {
  const src = String(tokens[idx].attrGet('src') ?? '')
  const alt = esc(tokens[idx].content || src)
  const url = /^https?:/i.test(src) ? src : (env as Env).host.image(decode(src))
  return url ? `<img src="${esc(url)}" alt="${alt}">` : `<span class="missing">${alt}</span>`
}

function wikilink(state: StateInline, silent: boolean) {
  const src = state.src
  const start = state.pos
  const embed = src.charCodeAt(start) === 0x21
  const open = embed ? start + 1 : start
  if (src.charCodeAt(open) !== 0x5b || src.charCodeAt(open + 1) !== 0x5b) return false
  const end = src.indexOf(']]', open + 2)
  if (end < 0) return false
  const inner = src.slice(open + 2, end)
  if (!inner.trim() || inner.includes('\n') || inner.includes('[')) return false
  if (!silent) {
    const bar = inner.indexOf('|')
    const target = (bar < 0 ? inner : inner.slice(0, bar)).trim()
    const alias = bar < 0 ? '' : inner.slice(bar + 1).trim()
    const token = state.push('wikilink', '', 0)
    token.meta = { target, alias, embed }
  }
  state.pos = end + 2
  return true
}

const decode = (s: string) => {
  try {
    return decodeURI(s)
  } catch {
    return s
  }
}

const bare = (target: string) => target.split('#')[0].trim()

md.renderer.rules.wikilink = (tokens, idx, _o, env: unknown) => {
  const { target, alias, embed } = tokens[idx].meta as { target: string; alias: string; embed: boolean }
  const label = esc(alias || target.replace('#', ' > '))
  const attr = esc(target)
  if (embed && IMAGE.test(bare(target))) {
    const url = (env as Env).host.image(bare(target))
    if (url) return `<img src="${esc(url)}" alt="${esc(alias || target)}">`
    return `<a class="missing" data-wikilink="${attr}" tabindex="0" role="link">${label}</a>`
  }
  const classes = [embed ? 'embed' : '', (env as Env).host.exists(bare(target)) ? '' : 'missing'].filter(Boolean).join(' ')
  return `<a${classes ? ` class="${classes}"` : ''} data-wikilink="${attr}" tabindex="0" role="link">${label}</a>`
}

function tag(state: StateInline, silent: boolean) {
  const src = state.src
  const start = state.pos
  if (src.charCodeAt(start) !== 0x23) return false
  if (start > 0 && !/[\s(]/.test(src[start - 1])) return false
  const m = /^#([\p{L}\p{N}_/-]+)/u.exec(src.slice(start))
  if (!m || /^\d+$/.test(m[1])) return false
  if (!silent) {
    const token = state.push('tag', '', 0)
    token.content = m[1]
  }
  state.pos += m[0].length
  return true
}
md.renderer.rules.tag = (tokens, idx) => `<span data-tag="${esc(tokens[idx].content)}">#${esc(tokens[idx].content)}</span>`

function mark(state: StateInline, silent: boolean) {
  const start = state.pos
  if (state.src.charCodeAt(start) !== 0x3d || state.src.charCodeAt(start + 1) !== 0x3d) return false
  const end = state.src.indexOf('==', start + 2)
  if (end < 0 || end + 2 > state.posMax || end === start + 2 || /\s/.test(state.src[start + 2])) return false
  if (!silent) {
    state.push('mark_open', 'mark', 1)
    const max = state.posMax
    state.pos = start + 2
    state.posMax = end
    state.md.inline.tokenize(state)
    state.posMax = max
    state.push('mark_close', 'mark', -1)
  }
  state.pos = end + 2
  return true
}

md.inline.ruler.before('emphasis', 'mark', mark)
md.inline.ruler.before('link', 'wikilink', wikilink)
md.inline.ruler.before('text', 'tag', tag)

md.renderer.rules.task_box = (tokens, idx, _o, env: unknown) => {
  const { line, checked } = tokens[idx].meta as { line: number; checked: boolean }
  const disabled = (env as Env).readonly ? ' disabled' : ''
  return `<input type="checkbox" aria-label="Task" data-line="${line}"${checked ? ' checked' : ''}${disabled}> `
}

function tasks(state: StateCore) {
  const t = state.tokens
  for (let i = 0; i + 2 < t.length; i++) {
    if (t[i].type !== 'list_item_open' || t[i + 1].type !== 'paragraph_open' || t[i + 2].type !== 'inline') continue
    const inline = t[i + 2]
    const m = TASK.exec(inline.content)
    const first = inline.children?.[0]
    if (!m || !first || first.type !== 'text' || !TASK.test(first.content)) continue
    first.content = first.content.replace(TASK, '')
    inline.content = inline.content.replace(TASK, '')
    const box = new state.Token('task_box', '', 0)
    box.meta = { line: t[i].map?.[0] ?? 0, checked: m[1] !== ' ' }
    inline.children!.unshift(box)
    t[i].attrJoin('class', 'task')
    if (m[1] !== ' ') t[i].attrJoin('class', 'done')
  }
}

function callouts(state: StateCore) {
  const t = state.tokens
  for (let i = 0; i + 2 < t.length; i++) {
    if (t[i].type !== 'blockquote_open' || t[i + 1].type !== 'paragraph_open' || t[i + 2].type !== 'inline') continue
    const inline = t[i + 2]
    const m = CALLOUT.exec(inline.content)
    if (!m) continue
    const raw = m[1].toLowerCase()
    const kind = ALIASES[raw] ?? raw
    const type = TYPES.has(kind) ? kind : 'note'
    const title = m[3].trim() || type.charAt(0).toUpperCase() + type.slice(1)
    const rest = inline.content.slice(m[0].length).replace(/^\n/, '')
    let depth = 0
    let close = i
    for (let j = i; j < t.length; j++) {
      depth += t[j].nesting
      if (depth === 0) {
        close = j
        break
      }
    }
    t[i].type = 'callout_open'
    t[i].meta = { type, title, fold: m[2] === '-' ? 'closed' : m[2] === '+' ? 'open' : '' }
    t[close].type = 'callout_close'
    if (rest.trim()) {
      inline.content = rest
      inline.children = []
      state.md.inline.parse(rest, state.md, state.env, inline.children)
    } else {
      t.splice(i + 1, 3)
    }
  }
}

md.core.ruler.push('tasks', tasks)
md.core.ruler.push('callouts', callouts)

md.renderer.rules.callout_open = (tokens, idx, _o, env: unknown) => {
  const { type, title, fold } = tokens[idx].meta as { type: string; title: string; fold: string }
  const foldAttr = fold ? ` data-fold="${fold}"` : ''
  const chevron = fold ? '<svg class="callout-fold" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>' : ''
  return `<div class="callout" data-type="${type}"${foldAttr}><div class="callout-title"${fold ? ' tabindex="0" role="button"' : ''}>${icon(type)}<span>${md.renderInline(title, env as Env)}</span>${chevron}</div><div class="callout-body">`
}
md.renderer.rules.callout_close = () => '</div></div>\n'

export const renderMarkdown = (src: string, host: RenderHost, opts: { readonly?: boolean } = {}): string => md.render(src, { host, readonly: opts.readonly } satisfies Env)

export function toggleTask(src: string, line: number): string {
  const parts = src.split('\n')
  const text = parts[line]
  if (text === undefined) return src
  const next = text.replace(/^(\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[)([ xX])(\])(?=\s)/, (_, a, b, c) => `${a}${b === ' ' ? 'x' : ' '}${c}`)
  if (next === text) return src
  parts[line] = next
  return parts.join('\n')
}


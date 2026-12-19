import { MarkdownManager } from '@tiptap/markdown'
import { getSchema, type JSONContent } from '@tiptap/core'
import { Node as PMNode, type Schema } from '@tiptap/pm/model'
import { BLOCKS, CALLOUT, WIKILINK, linkParts, noteExtensions } from './schema'

export type Note = { front: string; body: string; eol: string }

const FRONT = /^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/

export function splitNote(text: string): Note {
  const eol = text.includes('\r\n') ? '\r\n' : '\n'
  const m = FRONT.exec(text)
  return { front: m ? m[0] : '', body: m ? text.slice(m[0].length) : text, eol }
}

const word = (c: string | undefined) => !!c && /[\p{L}\p{N}]/u.test(c)
const blank = (c: string | undefined) => !c || /\s/.test(c)

export function escapeText(text: string): string {
  const stars = text.split('*').length > 2
  return text
    .replace(/\\(?=[!-/:-@[-`{-~])/g, '\\\\')
    .replace(/`/g, '\\`')
    .replace(/~~/g, '\\~\\~')
    .replace(/\[(?=[^\]]*\]\()/g, '\\[')
    .replace(/[*_]/g, (c, i: number, all: string) => {
      const a = all[i - 1]
      const b = all[i + 1]
      if (blank(a) && blank(b)) return c
      if (word(a) && word(b) && (c === '_' || !stars)) return c
      return `\\${c}`
    })
}

let manager: MarkdownManager | null = null
let schema: Schema | null = null

const inCode = (n?: JSONContent) => n?.type === 'codeBlock' || (n?.marks ?? []).some((k) => k.type === 'code')

function md(): MarkdownManager {
  if (manager) return manager
  const m = new MarkdownManager({ extensions: noteExtensions(), indentation: { style: 'space', size: 2 } })
  Object.assign(m, { encodeTextForMarkdown: (text: string, node: JSONContent, parent?: JSONContent) => (inCode(parent) || inCode(node) ? text : escapeText(text)) })
  return (manager = m)
}

const RAW = [CALLOUT, /^%%/, /^\$\$/, /^\[\^[^\]]+\]:/]

const isRaw = (type: string, raw: string) => type === 'html' || type === 'def' || RAW.some((r) => r.test(raw))

const blockText = (node: JSONContent) => md().serialize({ type: 'doc', content: [node] })

export const pmDoc = (doc: JSONContent): PMNode => {
  schema ??= getSchema(noteExtensions())
  return PMNode.fromJSON(schema, doc)
}

const normalize = (doc: JSONContent): JSONContent => pmDoc(doc).toJSON()

export function toDoc(body: string): JSONContent {
  const text = body.replace(/\r\n/g, '\n')
  const tokens = md().instance.lexer(text)
  if (tokens.map((t: { raw: string }) => t.raw).join('') !== text) return normalize(md().parse(text))
  const content: JSONContent[] = []
  for (const t of tokens) {
    const last = content.at(-1)
    if (t.type === 'space') {
      if (last) last.attrs!.gap += t.raw
      continue
    }
    const lead = /^\n*/.exec(t.raw)![0]
    if (last) last.attrs!.gap += lead
    const raw = t.raw.slice(lead.length).replace(/\n+$/, '')
    const parsed = isRaw(t.type, raw) ? [] : (md().parse(raw).content ?? [])
    const node = parsed.length === 1 && BLOCKS.includes(parsed[0].type ?? '') ? parsed[0] : { type: 'rawBlock', attrs: { raw } }
    node.attrs = { ...node.attrs, src: raw, gap: t.raw.slice(lead.length + raw.length), idx: content.length }
    content.push(node)
  }
  const doc = normalize({ type: 'doc', content: content.length ? content : [{ type: 'paragraph' }] })
  for (const node of doc.content ?? []) if (node.attrs?.src != null) node.attrs.ser = blockText(node)
  return doc
}

function restyle(text: string, src: unknown) {
  const marker = typeof src === 'string' ? /^\s*([*+])\s/.exec(src)?.[1] : undefined
  return marker ? text.replace(/^(\s*)-(?=\s)/gm, `$1${marker}`) : text
}

function pieces(doc: JSONContent): string[] {
  const blocks = doc.content ?? []
  return blocks
    .map((node, i) => {
      const a = node.attrs ?? {}
      const text = blockText(node)
      const same = a.src != null && text === a.ser
      const empty = node.type === 'paragraph' && !node.content?.length
      const next = blocks[i + 1]
      const gap = !next ? '' : a.gap && a.idx != null && next.attrs?.idx === a.idx + 1 ? a.gap : empty ? '\n' : '\n\n'
      return (same ? a.src : empty ? '' : restyle(text, a.src)) + gap
    })
}

export const fromDoc = (doc: JSONContent): string => pieces(doc).join('')

const newlines = (s: string) => s.split('\n').length - 1

export function blockAt(doc: JSONContent, line: number): number {
  const parts = pieces(doc)
  let row = -/^\n*/.exec(parts.join(''))![0].length
  let hit = 0
  parts.forEach((part, i) => {
    if (row <= line) hit = i
    row += newlines(part)
  })
  return hit
}

export type Heading = { level: number; text: string; pos: number }

const leafLabel = (node: PMNode) => (node.type.name === 'wikilink' ? linkParts(WIKILINK.exec(node.attrs.raw)?.[2] ?? '').label : '')

export function outline(doc: PMNode): Heading[] {
  const out: Heading[] = []
  doc.forEach((node, pos) => {
    if (node.type.name === 'heading') out.push({ level: node.attrs.level, text: node.textBetween(0, node.content.size, '', leafLabel).trim(), pos })
  })
  return out
}

const HEAD = /^(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/

export function section(body: string, heading: string): string | null {
  if (!heading.trim()) return body
  const lines = body.split(/\r?\n/)
  let fence = ''
  const heads = lines.map((l) => {
    const f = /^\s*(`{3,}|~{3,})/.exec(l)?.[1]
    if (f && (!fence || (f[0] === fence[0] && f.length >= fence.length))) fence = fence ? '' : f
    return f || fence ? null : HEAD.exec(l)
  })
  const want = heading.trim().toLowerCase()
  const at = heads.findIndex((h) => h?.[2].trim().toLowerCase() === want)
  if (at < 0) return null
  const level = heads[at]![1].length
  const end = heads.findIndex((h, i) => i > at && (h?.[1].length ?? 7) <= level)
  return lines.slice(at + 1, end < 0 ? undefined : end).join('\n').trim()
}

export function joinNote(note: Note, markdown: string | null): string {
  if (markdown === null) return note.front + note.body
  const body = note.body.replace(/\r\n/g, '\n')
  const lead = /^\n*/.exec(body)![0]
  const trail = /\n*$/.exec(body)![0]
  const text = `${note.front}${lead}${markdown.replace(/^\n+|\n+$/g, '')}${markdown.trim() ? trail : ''}`
  return note.eol === '\n' ? text : text.replace(/\r?\n/g, '\r\n')
}

export type Prop = { key: string; value: string; list: boolean }

type Entry = Prop & { start: number; end: number }

function entries(lines: string[]): Entry[] {
  const out: Entry[] = []
  for (let i = 1; i < lines.length - 1; i++) {
    const m = /^([^\s#-][^:]*):[ \t]*(.*)$/.exec(lines[i])
    if (m) {
      out.push({ key: m[1].trim(), value: m[2].trim(), list: false, start: i, end: i + 1 })
      continue
    }
    const last = out.at(-1)
    if (!last || !/^\s|^-/.test(lines[i])) continue
    last.end = i + 1
    const item = /^\s*-\s+(.*)$/.exec(lines[i])
    if (item && !last.value) last.list = true
    if (last.list && item) last.value = last.value ? `${last.value}, ${item[1].trim()}` : item[1].trim()
  }
  return out
}

const frontLines = (front: string) => front.replace(/\r?\n$/, '').split(/\r?\n/)

export const readProps = (front: string): Prop[] => (front ? entries(frontLines(front)).map(({ key, value, list }) => ({ key, value, list })) : [])

export function writeProp(front: string, key: string, value: string): string {
  const eol = front.includes('\r\n') ? '\r\n' : '\n'
  const lines = frontLines(front)
  const hit = entries(lines).find((e) => e.key === key)
  if (!hit) return front
  const items = value.split(',').map((v) => v.trim()).filter(Boolean)
  const next = hit.list ? [`${key}:`, ...items.map((v) => `  - ${v}`)] : [`${key}: ${value.trim()}`.trimEnd()]
  lines.splice(hit.start, hit.end - hit.start, ...next)
  return lines.join(eol) + (/\r?\n$/.test(front) ? eol : '')
}

import type { Attachment } from './types'

export type DraftMode = 'replace' | 'append'
export type Draft = { text: string; attachments: Attachment[] }

const LANGUAGES: Record<string, string> = {
  luau: 'luau',
  lua: 'lua',
  ts: 'ts',
  tsx: 'tsx',
  mts: 'ts',
  js: 'js',
  jsx: 'jsx',
  mjs: 'js',
  json: 'json',
  md: 'md',
  toml: 'toml',
  yaml: 'yaml',
  yml: 'yaml',
  rs: 'rust',
  py: 'python',
  css: 'css',
  html: 'html',
  svelte: 'svelte',
  sh: 'sh',
}

export function languageFor(path: string): string {
  const name = path.slice(path.lastIndexOf('/') + 1)
  const dot = name.lastIndexOf('.')
  return dot > 0 ? (LANGUAGES[name.slice(dot + 1).toLowerCase()] ?? '') : ''
}

function fence(language: string, body: string): string {
  const longest = Math.max(2, ...(body.match(/`+/g) ?? []).map((run) => run.length))
  const ticks = '`'.repeat(longest + 1)
  return `${ticks}${language}\n${body}\n${ticks}`
}

export function selectionBlock(path: string, from: number, to: number, body: string): string {
  const lines = from === to ? `line ${from}` : `lines ${from}–${to}`
  return `\`${path}\` ${lines}\n${fence(languageFor(path), body)}`
}

export const terminalBlock = (body: string): string => fence('text', body)

export function mergeDraft(current: Draft, incoming: Draft, mode: DraftMode): Draft {
  if (mode === 'replace') return { text: incoming.text, attachments: [...incoming.attachments] }
  const text = current.text && incoming.text ? `${current.text}\n\n${incoming.text}` : current.text || incoming.text
  const known = new Set(current.attachments.map((a) => a.path))
  const added = incoming.attachments.filter((a) => !known.has(a.path) && known.add(a.path))
  return { text, attachments: [...current.attachments, ...added] }
}

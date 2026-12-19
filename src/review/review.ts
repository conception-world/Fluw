import type { CheckResult, Item } from '../chat/types'

export type Touched = { chat: string; title: string; paths: string[] }

export type Point = { sha: string; label: string }

export function restoreLabel(text: string): string {
  const line = text.split('\n').map((l) => l.trim()).find((l) => l !== '') ?? ''
  const chars = [...line]
  return chars.length > 60 ? chars.slice(0, 60).join('') + '…' : line
}

export function points(items: Item[], reviewBase: string | null): Point[] {
  const marks = items
    .flatMap((i) => (i.kind === 'user' && i.checkpoint ? [{ sha: i.checkpoint, label: restoreLabel(i.text) }] : []))
    .reverse()
  if (marks.length) marks[marks.length - 1].label = 'Start of chat'
  return reviewBase ? [{ sha: reviewBase, label: 'Last commit from review' }, ...marks] : marks
}

export function defaultBase(items: Item[], reviewBase: string | null): string | null {
  if (reviewBase) return reviewBase
  const first = items.find((i) => i.kind === 'user' && i.checkpoint)
  return first && first.kind === 'user' ? (first.checkpoint ?? null) : null
}

export const sinceLabel = (p: Point | undefined): string => (p ? `Changes since ${p.label}` : 'Changes')

export const fixMessage = (results: CheckResult[]): string =>
  'These checks failed. Fix them:\n\n' +
  results
    .filter((r) => !r.ok)
    .map((r) => `### ${r.name}\n\`\`\`\n${r.output}\n\`\`\``)
    .join('\n\n')

export function latest() {
  let n = 0
  return { next: () => ++n, current: () => n, is: (ticket: number) => ticket === n }
}

export function splitPath(path: string): { name: string; dir: string } {
  const i = path.lastIndexOf('/')
  return i < 0 ? { name: path, dir: '' } : { name: path.slice(i + 1), dir: path.slice(0, i) }
}

export function lineNumbers(signs: string[], start: number): (number | null)[] {
  let n = start
  return signs.map((s) => (s === '-' ? null : n++))
}

export const statusLetter = (s: 'modified' | 'added' | 'deleted'): string => (s === 'modified' ? 'M' : s === 'added' ? 'A' : 'D')

export function othersText(others: Touched[], verb: 'Restoring' | 'Discarding'): string {
  const said = others.map((o) => `${o.title} also changed ${o.paths.join(', ')} after this point.`).join(' ')
  return `${said} ${verb} will undo ${others.length === 1 ? 'its' : 'their'} work too.`
}

export function othersByPath(others: Touched[]): Record<string, string[]> {
  const out: Record<string, string[]> = {}
  for (const o of others) for (const p of o.paths) (out[p] ??= []).push(o.title)
  return out
}

export const chipText = (titles: string[]): string => `also in ${titles[0]}${titles.length > 1 ? ` +${titles.length - 1}` : ''}`

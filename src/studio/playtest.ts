import { terminalBlock } from '../chat/ask'
import { mainSpot, parseOutput, type ErrorEntry, type Index, type SourceNode } from './output'

export type PlayError = { message: string; raw: string; file: string | null; line: number | null }

export function scriptPaths(root: SourceNode): Map<string, string[]> {
  const paths = new Map<string, string[]>()
  const walk = (node: SourceNode, path: string[]) => {
    const file = node.filePaths?.find((f) => /\.luau?$/i.test(f))?.replace(/\\/g, '/')
    if (file && path.length && !paths.has(file)) paths.set(file, path)
    for (const child of node.children ?? []) walk(child, [...path, child.name])
  }
  walk(root, [])
  return paths
}

export const same = (a: string | null, b: string | null): boolean =>
  a === null || b === null ? a === b : a.replace(/\r/g, '') === b.replace(/\r/g, '')

export function linesOf(text: string): string[] {
  const plain = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '')
  return plain ? plain.split('\n') : []
}

export function errorsAfter(text: string, nonce: string, index: Index | null = null, mark = 0): PlayError[] {
  const lines = linesOf(text)
  const at = lines.map((l) => l.includes(nonce)).lastIndexOf(true)
  const from = at >= 0 ? at + 1 : mark <= lines.length ? mark : 0
  const seen = new Set<string>()
  const found: PlayError[] = []
  for (const row of parseOutput(lines.slice(from).join('\n'), index)) {
    if (row.kind !== 'error' || seen.has(row.raw)) continue
    seen.add(row.raw)
    const spot = mainSpot(row as ErrorEntry)
    found.push({ message: row.message, raw: row.raw, file: spot?.file ?? null, line: spot?.line ?? null })
  }
  return found
}

export const fixText = (errors: PlayError[]): string =>
  `The Studio test found these errors. Fix them.\n\n${terminalBlock(errors.map((e) => e.raw).join('\n\n'))}`

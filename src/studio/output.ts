import { terminalBlock } from '../chat/ask'

export type Frame = { path: string; file: string | null; line: number; inProject: boolean; package: boolean }
export type ErrorEntry = { kind: 'error'; message: string; raw: string; frames: Frame[]; count: number }
export type OutputRow = ErrorEntry | { kind: 'line'; text: string; warn: boolean }
export type SourceNode = { name: string; filePaths?: string[]; children?: SourceNode[] }
export type Index = Map<string, string>

export const MAX_ROWS = 2000
export const FIX_PROMPT = 'Fix this error.'

const BEGIN = /^(?:Info: )?Stack Begin\s*$/
const END = /^(?:Info: )?Stack End\s*$/
const FRAME = /^(?:Info: )?Script '(.+)', Line (\d+)/
const HEAD = /^([^\s:][^:]*):(\d+): (.*)$/
const YIELD = /^Infinite yield possible/
const PACKAGE = /(^|\/)(Packages|ServerPackages|DevPackages)\/|\/_Index\//
const ALIASES: [RegExp, string][] = [
  [/^Players\.[^.]+\.PlayerScripts\./, 'StarterPlayer.StarterPlayerScripts.'],
  [/^Players\.[^.]+\.PlayerGui\./, 'StarterGui.'],
  [/^Players\.[^.]+\.Backpack\./, 'StarterPack.'],
  [/^Workspace\.[^.]+\./, 'StarterPlayer.StarterCharacterScripts.'],
]

export function scriptIndex(root: SourceNode): Index {
  const index: Index = new Map()
  const walk = (node: SourceNode, path: string) => {
    const file = node.filePaths?.find((f) => /\.luau?$/i.test(f))
    if (file && path && !index.has(path)) index.set(path, file.replace(/\\/g, '/'))
    for (const child of node.children ?? []) walk(child, path ? `${path}.${child.name}` : child.name)
  }
  walk(root, '')
  return index
}

export function frameOf(path: string, line: number, index: Index | null): Frame {
  const clean = path.replace(/^game\./, '')
  const alias = ALIASES.find(([from]) => from.test(clean))
  const file = index?.get(clean) ?? (alias ? index?.get(clean.replace(alias[0], alias[1])) : undefined) ?? null
  return { path, file, line, inProject: file !== null, package: file !== null && PACKAGE.test(file) }
}

export const mainSpot = (e: ErrorEntry): Frame | null => e.frames.find((f) => f.inProject && !f.package) ?? null

function head(text: string) {
  const m = HEAD.exec(text)
  return m && m[1].includes('.') ? { path: m[1], line: Number(m[2]) } : null
}

export function parseOutput(text: string, index: Index | null = null): OutputRow[] {
  const lines = text.replace(/\r\n?/g, '\n').split('\n')
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop()
  const out: OutputRow[] = []
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    const at = head(line)
    const stacked = BEGIN.test(lines[i + 1] ?? '')
    if (!at && !stacked) {
      out.push({ kind: 'line', text: line, warn: false })
      continue
    }
    const raw = [line]
    const stack: [string, number][] = []
    if (stacked) {
      raw.push(lines[i + 1])
      let j = i + 2
      for (; j < lines.length && FRAME.test(lines[j]); j++) {
        raw.push(lines[j])
        const f = FRAME.exec(lines[j])!
        stack.push([f[1], Number(f[2])])
      }
      if (END.test(lines[j] ?? '')) raw.push(lines[j++])
      i = j - 1
    }
    if (YIELD.test(line)) {
      raw.forEach((t, n) => out.push({ kind: 'line', text: t, warn: n === 0 }))
      continue
    }
    const joined = raw.join('\n')
    const last = out[out.length - 1]
    if (last?.kind === 'error' && last.raw === joined) {
      last.count++
      continue
    }
    const first = stack[0]
    const spots: [string, number][] = at && !(first && first[0] === at.path && first[1] === at.line) ? [[at.path, at.line], ...stack] : stack
    out.push({ kind: 'error', message: line, raw: joined, frames: spots.map(([p, l]) => frameOf(p, l, index)), count: 1 })
  }
  return out.slice(-MAX_ROWS)
}

export function fixText(e: ErrorEntry): string {
  const list = e.frames.map((f) => {
    const where = f.file ? `${f.file}:${f.line}${f.package ? ' (package)' : ''}` : `${f.path}:${f.line} (not in the project)`
    return `- ${where}`
  })
  const body = list.length ? `${e.raw}\n\nFrames:\n${list.join('\n')}` : e.raw
  return `${FIX_PROMPT}\n\n${terminalBlock(body)}`
}

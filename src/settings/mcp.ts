import type { DiffLine } from '../chat/tools'
import type { Account } from '../accounts/ipc'
import type { Cli, McpEntry, McpServer, McpTest } from './ipc'

const CONTEXT = 3

export const CLI_NAMES: Record<Cli, string> = { claude: 'Claude Code', codex: 'Codex' }
export const SHORT_CLI: Record<Cli, string> = { claude: 'Claude', codex: 'Codex' }

const split = (line: string): string[] => [...line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((m) => m[1] ?? m[2] ?? m[3])

export function toEntry(name: string, line: string, envText: string, clis: Cli[]): { entry: McpEntry } | { error: string } {
  name = name.trim()
  line = line.trim()
  if (!name) return { error: 'Enter a name' }
  if (!/^[\w-]+$/.test(name)) return { error: 'Use letters, digits, - or _ in the name' }
  if (!line) return { error: 'Enter a command or URL' }
  const env: Record<string, string> = {}
  for (const raw of envText.split('\n').map((l) => l.trim()).filter(Boolean)) {
    const at = raw.indexOf('=')
    if (at < 1) return { error: 'Write each variable as NAME=value' }
    env[raw.slice(0, at).trim()] = raw.slice(at + 1).trim()
  }
  if (!clis.length) return { error: 'Pick Claude Code, Codex or both' }
  if (line.startsWith('http')) return { entry: { name, kind: 'http', command: '', args: [], url: line, env, clis } }
  const [command, ...args] = split(line)
  return { entry: { name, kind: 'stdio', command, args, url: '', env, clis } }
}

export function changeLines(before: string, after: string): DiffLine[] {
  const a = before ? before.split('\n') : []
  const b = after ? after.split('\n') : []
  let head = 0
  while (head < a.length && head < b.length && a[head] === b[head]) head++
  let tail = 0
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++
  const same = (text: string): DiffLine => ({ sign: ' ', text })
  return [
    ...a.slice(Math.max(0, head - CONTEXT), head).map(same),
    ...a.slice(head, a.length - tail).map((text): DiffLine => ({ sign: '-', text })),
    ...b.slice(head, b.length - tail).map((text): DiffLine => ({ sign: '+', text })),
    ...a.slice(a.length - tail, a.length - tail + CONTEXT).map(same),
  ]
}

export function middle(text: string, max: number): string {
  if (text.length <= max) return text
  const keep = max - 3
  return `${text.slice(0, Math.ceil(keep / 2)).trimEnd()} … ${text.slice(text.length - Math.floor(keep / 2)).trimStart()}`
}

// AVISO: must match the 401 text in test_http, src-tauri/src/integrations.rs
export const NEEDS_SIGN_IN = 'Needs sign-in'

export const signInClis = (s: Pick<McpServer, 'clis' | 'scope'>, result: McpTest | 'testing' | undefined): Cli[] =>
  s.scope !== 'builtin' && typeof result === 'object' && result.text === NEEDS_SIGN_IN ? s.clis : []

export type SignInChoice = { cli: Cli; id: string; label: string }

export function signInChoices(s: Pick<McpServer, 'clis' | 'scope'>, result: McpTest | 'testing' | undefined, accounts: Pick<Account, 'id' | 'provider' | 'label'>[]): SignInChoice[] {
  const choices = signInClis(s, result).flatMap((cli) => {
    const mine = accounts.filter((a) => a.provider === cli)
    return mine.length ? mine.map((a) => ({ cli, id: a.id, label: a.label })) : [{ cli, id: cli, label: CLI_NAMES[cli] }]
  })
  const shared = (c: SignInChoice) => choices.some((o) => o.cli !== c.cli && o.label.toLowerCase() === c.label.toLowerCase())
  return choices.map((c) => (shared(c) ? { ...c, label: `${c.label} (${SHORT_CLI[c.cli]})` } : c))
}

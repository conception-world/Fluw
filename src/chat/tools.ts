import type { Conversation, Item, Tool } from './types'
import { pendingAsk } from './reduce'

export type Line = {
  icon: 'file' | 'pencil' | 'plus' | 'terminal' | 'search' | 'globe' | 'bot' | 'plug' | 'list' | 'book' | 'note' | 'kanban' | 'canvas' | 'layers' | 'image' | 'box'
  verb: string
  target: string
  file?: string
  code?: boolean
}
export type Row = Item | { kind: 'group'; tools: Tool[]; label: string }
export type DiffLine = { sign: '+' | '-' | ' '; text: string }

const str = (v: unknown) => (typeof v === 'string' ? v : '')
const patches = (i: Record<string, unknown>): Record<string, any>[] => (Array.isArray(i.changes) ? (i.changes as Record<string, any>[]) : [])
const base = (p: string) => p.replace(/\\/g, '/').split('/').pop() || p
const MCP = /^mcp__(.+?)__(.+)$/
const FLUW = /^mcp__fluw__(.+)$/
const MCP_READ = /^mcp__.+__(list_|get_|read_|search_|inspect_|script_read$|script_grep$|script_search$)/
const FALLBACK_KEYS = ['command', 'file_path', 'path', 'pattern', 'url', 'query', 'description']
const AGENTS = ['Agent', 'Task', 'Workflow']
const READS = ['Read', 'Grep', 'Glob', 'LS', 'WebFetch', 'WebSearch']

export const isAgent = (t: Tool) => AGENTS.includes(t.name)

const stem = (p: string) => base(p).replace(/\.(md|canvas)$/i, '')

function fluw(t: Tool, name: string): Line | null {
  const i = t.input
  const path = str(i.path).replace(/\\/g, '/').replace(/^Workspace\//, '')
  const done = t.result !== undefined && !t.error ? t.result.split('\n')[0] : ''
  const wrote = (icon: Line['icon'], pending: string, target: string): Line => (done ? { icon, verb: done, target: '' } : { icon, verb: pending, target })
  const note = path.startsWith('Vault/') ? 'book' : 'note'
  switch (name) {
    case 'open_file':
      return { icon: 'file', verb: 'Opened', target: path }
    case 'workspace_list':
      return { icon: 'layers', verb: 'Listed', target: str(i.tool) ? str(i.tool)[0].toUpperCase() + str(i.tool).slice(1) : 'Workspace' }
    case 'note_read':
      return { icon: note, verb: 'Read note', target: stem(path) }
    case 'note_write':
      return wrote(note, 'Writing note', stem(path))
    case 'board_read':
      return { icon: 'kanban', verb: 'Read board', target: stem(path) }
    case 'board_add_card':
    case 'board_move_card':
    case 'board_update_card':
      return wrote('kanban', 'Changing board', stem(path))
    case 'canvas_read':
      return { icon: 'canvas', verb: 'Read canvas', target: stem(path) }
    case 'canvas_add_node':
    case 'canvas_link':
      return wrote('canvas', 'Changing canvas', stem(path))
    case 'present_images': {
      const n = Array.isArray(i.paths) ? i.paths.length : 0
      return { icon: 'image', verb: t.result === undefined ? 'Showing' : 'Showed', target: `${n} ${n === 1 ? 'image' : 'images'}` }
    }
    case 'present_model':
      return { icon: 'box', verb: t.result === undefined ? 'Showing' : 'Showed', target: base(str(i.path)) }
  }
  return null
}

export function describe(t: Tool): Line {
  const i = t.input
  const path = str(i.file_path) || str(i.path)
  switch (t.name) {
    case 'Read':
      return { icon: 'file', verb: 'Read', target: path, file: path }
    case 'Edit':
    case 'MultiEdit':
      return { icon: 'pencil', verb: 'Edited', target: path, file: path }
    case 'Write':
      return { icon: 'plus', verb: 'Created', target: path, file: path }
    case 'ApplyPatch': {
      const paths = patches(i).map((c) => str(c.path)).filter(Boolean)
      return { icon: 'pencil', verb: 'Edited', target: paths.map(base).join(', '), file: paths[0] }
    }
    case 'Bash':
      return { icon: 'terminal', verb: 'Ran', target: str(i.command), code: true }
    case 'Grep':
      return { icon: 'search', verb: 'Searched for', target: str(i.pattern), code: true }
    case 'Glob':
      return { icon: 'search', verb: 'Listed', target: str(i.pattern), code: true }
    case 'WebFetch':
      return { icon: 'globe', verb: 'Fetched', target: str(i.url) }
    case 'WebSearch':
      return { icon: 'globe', verb: 'Searched the web for', target: str(i.query) }
  }
  if (isAgent(t)) {
    return { icon: 'bot', verb: 'Subagent', target: str(i.description) || str(i.prompt).split('\n')[0] }
  }
  const f = FLUW.exec(t.name)
  const own = f && fluw(t, f[1])
  if (own) return own
  const m = MCP.exec(t.name)
  if (m) return { icon: 'plug', verb: m[1], target: m[2] }
  const key = FALLBACK_KEYS.find((k) => str(i[k]))
  return { icon: 'list', verb: t.name, target: key ? str(i[key]) : '', file: path || undefined }
}

const isRead = (i: Item): i is Tool =>
  i.kind === 'tool' && i.result !== undefined && !i.error && (READS.includes(i.name) || MCP_READ.test(i.name))

const plural = (n: number, one: string, many = one + 's') => `${n} ${n === 1 ? one : many}`

function groupLabel(tools: Tool[]) {
  const files = tools.filter((t) => t.name === 'Read').length
  const searches = tools.filter((t) => t.name === 'Grep' || t.name === 'Glob').length
  const other = tools.length - files - searches
  const parts = []
  if (files) parts.push(`Read ${plural(files, 'file')}`)
  if (searches) parts.push(`searched ${plural(searches, 'time')}`)
  if (other) parts.push(`${other} ${other === 1 ? 'other' : 'others'}`)
  const s = parts.join(', ')
  return s[0].toUpperCase() + s.slice(1)
}

export function rows(items: Item[]): Row[] {
  const out: Row[] = []
  let run: Tool[] = []
  const flush = () => {
    if (run.length >= 2) out.push({ kind: 'group', tools: run, label: groupLabel(run) })
    else out.push(...run)
    run = []
  }
  for (const i of items) {
    if (isRead(i)) run.push(i)
    else {
      flush()
      out.push(i)
    }
  }
  flush()
  return out
}

const lines = (s: string, sign: '+' | '-'): DiffLine[] =>
  s === '' ? [] : s.replace(/\n$/, '').split('\n').map((text) => ({ sign, text }))

const editLines = (e: Record<string, unknown>) => [...lines(str(e.old_string), '-'), ...lines(str(e.new_string), '+')]

const patchLines = (c: Record<string, any>): DiffLine[] => {
  const text = str(c.diff)
  if (c.kind?.type === 'add') return lines(text, '+')
  if (c.kind?.type === 'delete') return lines(text, '-')
  return text
    .split('\n')
    .filter((l) => (l.startsWith('+') || l.startsWith('-')) && !l.startsWith('+++') && !l.startsWith('---'))
    .map((l) => ({ sign: l[0] as '+' | '-', text: l.slice(1) }))
}

export function diff(t: Tool): DiffLine[] | null {
  if (t.name === 'Edit') return editLines(t.input)
  if (t.name === 'MultiEdit') {
    const edits = Array.isArray(t.input.edits) ? (t.input.edits as Record<string, unknown>[]) : []
    return edits.flatMap(editLines)
  }
  if (t.name === 'Write') return lines(str(t.input.content), '+')
  if (t.name === 'ApplyPatch') return patches(t.input).flatMap(patchLines)
  return null
}

export const tally = (d: DiffLine[]) => ({
  added: d.filter((l) => l.sign === '+').length,
  removed: d.filter((l) => l.sign === '-').length,
})

export function activity(c: Conversation): string | null {
  if (!c.working) return null
  if (c.items.some((i) => i.kind === 'present' && i.state === 'open')) return 'Waiting for you'
  const t = [...c.items].reverse().find((i): i is Tool => i.kind === 'tool' && i.result === undefined)
  if (t) {
    const i = t.input
    const name = base(str(i.file_path) || str(i.path))
    if (t.name === 'Read') return `Reading ${name}`
    if (t.name === 'Edit' || t.name === 'MultiEdit') return `Editing ${name}`
    if (t.name === 'Write') return `Creating ${name}`
    if (t.name === 'ApplyPatch') return 'Editing files'
    if (t.name === 'Bash') return `Running ${str(i.command).slice(0, 48)}`
    if (t.name === 'Grep' || t.name === 'Glob') return `Searching for ${str(i.pattern)}`
    if (isAgent(t)) return 'Running a subagent'
    const f = FLUW.exec(t.name)
    if (f && fluw(t, f[1])) return describe(t).verb
    const m = MCP.exec(t.name)
    if (m) return `Using ${m[1]}`
  }
  if (c.live?.thinking && !c.live.text) return 'Thinking'
  if (c.live?.text) return 'Writing'
  if (pendingAsk(c)) return 'Waiting for you'
  return 'Working'
}

export function relative(path: string, root: string): string {
  const p = path.replace(/\\/g, '/')
  const r = root.replace(/\\/g, '/').replace(/\/$/, '')
  return r && p.toLowerCase().startsWith(r.toLowerCase() + '/') ? p.slice(r.length + 1) : p
}

export type Question = {
  question: string
  header: string
  multiSelect: boolean
  options: { label: string; description: string }[]
}

export function answers(questions: Question[], picked: string[][], other: string[]): Record<string, string> | null {
  if (!questions.length) return null
  const out: Record<string, string> = {}
  for (let i = 0; i < questions.length; i++) {
    const free = (other[i] ?? '').trim()
    const chosen = picked[i] ?? []
    if (!free && !chosen.length) return null
    out[questions[i].question] = free || chosen.join(', ')
  }
  return out
}

export type ChatStatus = 'idle' | 'running' | 'waiting' | 'error'
export type Mode = 'default' | 'acceptEdits' | 'plan' | 'auto'

export type ChatMeta = {
  id: string
  title: string
  created: number
  sessionId: string | null
  status: ChatStatus
  unread: boolean
  model: string
  activeModel: string
  mode: Mode
  effort: string
  ultracode: boolean
  operator: 'claude' | 'codex' | 'free'
  added: number
  removed: number
  contextTokens: number
  contextWindow: number
  costUsd: number
  remoteUrl: string | null
  reviewBase: string | null
  studioFree: boolean
  auto: { rule: string; reason: string } | null
  account: string | null
  fallback: boolean
  lead: boolean
  summary: string
}

export type NightItem = { id: string; project: string; chat: string; title: string; text: string; attachments: string[]; created: number }
export type NightResult = {
  project: string
  chat: string
  title: string
  outcome: 'done' | 'error' | 'needsYou' | 'ceiling' | 'time'
  summary: string
  at: number
  ceiling?: number
}
export type NightReport = { started: number; ended: number; results: NightResult[] }

export type Model = { value: string; displayName: string; description: string; efforts: string[] }
export type Command = {
  name: string
  description: string
  hint: string
  kind: 'builtin' | 'skill' | 'plugin' | 'mcp' | 'command'
}

export type Attachment = { name: string; path: string; image: boolean }
export type Tool = {
  kind: 'tool'
  id: string
  name: string
  input: Record<string, unknown>
  result?: string
  error?: boolean
  images: string[]
}
export type Ask = {
  kind: 'ask'
  requestId: string
  tool: string
  input: Record<string, unknown>
  state: 'open' | 'allowed' | 'denied' | 'expired'
}
export type PresentAnswer = { action: 'keep' | 'again'; picked?: string; note?: string }
export type Present = {
  kind: 'present'
  requestId: string
  model: boolean
  title: string
  paths: string[]
  note: string
  state: 'open' | 'answered' | 'expired'
  answer?: PresentAnswer
}
export type Item =
  | { kind: 'user'; text: string; attachments: Attachment[]; checkpoint?: string }
  | { kind: 'text'; text: string }
  | { kind: 'thinking'; text: string }
  | Tool
  | Ask
  | Present
  | { kind: 'notice'; tone: 'warn' | 'bad' | 'info'; text: string; action?: 'free' }
export type Todo = { content: string; status: 'pending' | 'in_progress' | 'completed'; activeForm?: string }
export type BackgroundTask = { id: string; type: string; description: string; start: number }
export type AgentRun = {
  id: string
  type: string
  description: string
  background: boolean
  start: number
  activity: string
  tools: number
  tokens: number
}
export type Conversation = {
  items: Item[]
  todos: Todo[]
  tasks: BackgroundTask[]
  agents: AgentRun[]
  live: { text: string; thinking: string } | null
  working: boolean
  turnStart: number | null
  stopped: boolean
  warned: boolean
}

export type FileChange = { path: string; status: 'modified' | 'added' | 'deleted'; added: number; removed: number; binary: boolean }
export type Changes = { base: string; files: FileChange[] }
export type HunkLine = { sign: '+' | '-' | ' '; text: string }
export type Hunk = { oldStart: number; oldLines: number; newStart: number; newLines: number; lines: HunkLine[] }
export type FileDiff = { path: string; binary: boolean; stamp: string; hunks: Hunk[] }
export type CheckResult = { name: string; ok: boolean; output: string }
export type Restored = { files: number; undo: string }

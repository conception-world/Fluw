import { formatTokens } from '../settings/tokens'
import type { AgentRun, Ask, BackgroundTask, Conversation, Mode, Present, Todo, Tool } from './types'

export const MODE_LABEL: Record<Mode, string> = {
  default: 'Manual',
  acceptEdits: 'Edit automatically',
  plan: 'Plan',
  auto: 'Auto',
}

const IMAGE_MIME = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']
const TODO_STATUS = ['pending', 'in_progress', 'completed']
const STUDIO_WRITES = ['__execute_luau', '__multi_edit']
const STOPPED = 'Stopped'

const backgroundTasks = (list: unknown): BackgroundTask[] =>
  Array.isArray(list)
    ? list.map((t) => ({ id: String(t?.task_id ?? ''), type: String(t?.task_type ?? ''), description: String(t?.description ?? ''), start: Number(t?.start_time) || 0 }))
    : []

export const empty = (): Conversation => ({ items: [], todos: [], tasks: [], agents: [], live: null, working: false, turnStart: null, stopped: false, warned: false })

const agentRun = (line: any): AgentRun => ({
  id: String(line.task_id ?? ''),
  type: String(line.subagent_type ?? ''),
  description: String(line.description ?? ''),
  background: line.is_backgrounded === true,
  start: Date.parse(line.written_at) || Date.now(),
  activity: '',
  tools: 0,
  tokens: 0,
})

const onTask = (c: Conversation, line: any) => {
  const run = c.agents.find((a) => a.id === line.task_id)
  if (line.subtype === 'task_started' && /agent/i.test(String(line.task_type)) && !run) c.agents.push(agentRun(line))
  else if (line.subtype === 'task_progress' && run) {
    run.activity = String(line.description ?? '')
    run.tools = Number(line.usage?.tool_uses) || run.tools
    run.tokens = Number(line.usage?.total_tokens) || run.tokens
  } else if (line.subtype === 'task_notification' || (line.subtype === 'task_updated' && line.patch?.status && line.patch.status !== 'running')) {
    c.agents = c.agents.filter((a) => a.id !== line.task_id)
  }
}

export const pendingAsk = (c: Conversation): Ask | null =>
  (c.items.find((i) => i.kind === 'ask' && i.state === 'open') as Ask | undefined) ?? null

const notice = (c: Conversation, tone: 'warn' | 'bad' | 'info', text: string, action?: 'free') =>
  c.items.push(action ? { kind: 'notice', tone, text, action } : { kind: 'notice', tone, text })

const expireAsks = (c: Conversation) => {
  for (const i of c.items) if ((i.kind === 'ask' || i.kind === 'present') && i.state === 'open') i.state = 'expired'
}

const PRESENT = /^mcp__fluw__present_(images|model)$/

const present = (line: any): Present | null => {
  const kind = PRESENT.exec(String(line.request.tool_name))?.[1]
  if (!kind || !String(line.request_id).startsWith('fluw-tool-')) return null
  const input = line.request.input ?? {}
  const paths = kind === 'model' ? [input.path] : Array.isArray(input.paths) ? input.paths : []
  return {
    kind: 'present',
    requestId: line.request_id,
    model: kind === 'model',
    title: typeof input.title === 'string' ? input.title : '',
    paths: paths.filter((p: unknown): p is string => typeof p === 'string'),
    note: typeof input.note === 'string' ? input.note : '',
    state: 'open',
  }
}

const findTool = (c: Conversation, id: string): Tool | undefined => {
  for (let n = c.items.length - 1; n >= 0; n--) {
    const i = c.items[n]
    if (i.kind === 'tool' && i.id === id) return i
  }
}

const resultText = (content: unknown): string => {
  if (typeof content === 'string') return content
  if (Array.isArray(content)) {
    const texts = content.filter((b) => b?.type === 'text' && typeof b.text === 'string').map((b) => b.text)
    if (texts.length) return texts.join('\n')
    const rest = content.filter((b) => b?.type !== 'image')
    return rest.length ? JSON.stringify(rest) : ''
  }
  return content == null ? '' : JSON.stringify(content)
}

const imagesOf = (content: unknown): string[] => {
  if (!Array.isArray(content)) return []
  const out: string[] = []
  for (const b of content) {
    const s = b?.type === 'image' ? b.source : null
    if (s?.type === 'base64' && IMAGE_MIME.includes(s.media_type) && typeof s.data === 'string') {
      out.push(`data:${s.media_type};base64,${s.data}`)
    }
  }
  return out
}

const limitName = (type: unknown): string => {
  if (type === 'seven_day') return 'weekly'
  return typeof type === 'string' && type ? type.replace(/_/g, '-') : 'usage'
}

const resetLabel = (seconds: unknown): string => {
  if (typeof seconds !== 'number') return 'soon'
  const d = new Date(seconds * 1000)
  const day = d.toLocaleDateString('en-US', { weekday: 'short' })
  const time = d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', hour12: false })
  return `${day} ${time}`
}

const clock = (seconds: unknown): string | null =>
  typeof seconds === 'number'
    ? new Date(seconds * 1000).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', hour12: false })
    : null

const accountText = (line: any): { tone: 'warn' | 'info'; text: string } | null => {
  const at = clock(line.resetsAt)
  if (line.kind === 'switched') {
    const window = line.weekly ? 'weekly' : '5-hour'
    const why = line.hit
      ? `hit its ${window} limit${at ? `, resets ${at}` : ''}`
      : `reached ${Math.round(Number(line.percent))}% of its ${window} limit`
    return { tone: 'info', text: `Switched to ${line.to} \u00b7 ${line.from} ${why}` }
  }
  if (line.kind === 'allOut') {
    const head = `Every ${line.provider} account is at its limit.`
    return line.free
      ? { tone: 'info', text: `${head} Continuing on free models${at ? ` until ${at}` : ''}` }
      : { tone: 'warn', text: `${head} The first one resets ${at ? `at ${at}` : 'soon'}` }
  }
  if (line.kind === 'back') return { tone: 'info', text: `Back on ${line.to}` }
  if (line.kind === 'summary') return { tone: 'warn', text: `Couldn't carry the full session from ${line.from}. The chat goes on from a summary` }
  if (line.kind === 'freeAuto') return { tone: 'info', text: `Switched to Auto: ${line.name || line.model} isn't available` }
  return null
}

const settingText = (what: string, value: unknown): string | null => {
  const v = typeof value === 'string' ? value : ''
  if (what === 'model') return `Model changed to ${v || 'the default'}`
  if (what === 'mode') return `Mode changed to ${MODE_LABEL[v as Mode] ?? v}`
  if (what === 'effort') return `Effort changed to ${v || 'default'}`
  if (what !== 'ultracode') return null
  return `Ultracode ${value === true || v === 'true' || v === 'on' ? 'on' : 'off'}`
}

const isSub = (line: any) => typeof line?.parent_tool_use_id === 'string'

const onAssistant = (c: Conversation, line: any) => {
  const sub = isSub(line)
  if (!sub) c.live = null
  const blocks = line.message?.content
  if (!Array.isArray(blocks)) return
  for (const b of blocks) {
    if (b.type === 'text' && typeof b.text === 'string' && b.text) {
      if (!sub) c.items.push({ kind: 'text', text: b.text })
    } else if (b.type === 'thinking' && typeof b.thinking === 'string' && b.thinking.trim()) {
      if (!sub) c.items.push({ kind: 'thinking', text: b.thinking })
    } else if (b.type === 'tool_use') {
      const input = b.input ?? {}
      if (b.name === 'TodoWrite') {
        if (sub) continue
        const todos: Todo[] = Array.isArray(input.todos) ? input.todos : []
        c.todos = todos.map((t) => ({ ...t, status: TODO_STATUS.includes(t.status) ? t.status : 'pending' }))
        continue
      }
      c.items.push({ kind: 'tool', id: b.id, name: b.name, input, images: [] })
      const hit = STUDIO_WRITES.find((s) => String(b.name).endsWith(s))
      if (hit) notice(c, 'warn', `Changed Studio with \`${hit.slice(2)}\`. Fluw can't undo this, so check the place`)
    }
  }
}

const onUser = (c: Conversation, line: any) => {
  const blocks = line.message?.content
  if (!Array.isArray(blocks)) return
  for (const b of blocks) {
    if (b.type !== 'tool_result') continue
    const tool = findTool(c, b.tool_use_id)
    if (!tool) continue
    tool.result = resultText(b.content)
    tool.error = b.is_error === true
    tool.images.push(...imagesOf(b.content))
  }
}

const onStream = (c: Conversation, line: any) => {
  const e = line.event
  if (e?.type === 'message_stop') {
    c.live = null
    return
  }
  if (e?.type !== 'content_block_delta') return
  const d = e.delta
  if (d?.type === 'text_delta') (c.live ??= { text: '', thinking: '' }).text += d.text ?? ''
  else if (d?.type === 'thinking_delta') (c.live ??= { text: '', thinking: '' }).thinking += d.thinking ?? ''
}

export function reduce(c: Conversation, line: any): void {
  switch (line?.type) {
    case 'fluw_user':
      c.items.push({
        kind: 'user',
        text: line.text ?? '',
        attachments: line.attachments ?? [],
        ...(typeof line.checkpoint === 'string' ? { checkpoint: line.checkpoint } : {}),
      })
      c.working = true
      c.turnStart = typeof line.ts === 'number' ? line.ts : null
      c.stopped = false
      break
    case 'stream_event':
      if (!isSub(line)) onStream(c, line)
      break
    case 'assistant':
      onAssistant(c, line)
      break
    case 'user':
      onUser(c, line)
      break
    case 'control_request':
      if (line.request?.subtype === 'can_use_tool') {
        const shown = present(line)
        if (shown) {
          c.items.push(shown)
          break
        }
        c.items.push({
          kind: 'ask',
          requestId: line.request_id,
          tool: line.request.tool_name,
          input: line.request.input ?? {},
          state: 'open',
        })
      }
      break
    case 'fluw_reply': {
      const item = c.items.find((i): i is Ask | Present => (i.kind === 'ask' || i.kind === 'present') && i.requestId === line.requestId)
      if (item?.kind === 'ask') item.state = line.allow ? 'allowed' : 'denied'
      else if (item) {
        item.state = line.answer ? 'answered' : 'expired'
        if (line.answer) item.answer = line.answer
      }
      break
    }
    case 'fluw_stopped':
      expireAsks(c)
      c.live = null
      c.working = false
      c.turnStart = null
      c.stopped = true
      c.agents = c.agents.filter((a) => a.background)
      notice(c, 'info', STOPPED)
      break
    case 'fluw_exit':
      expireAsks(c)
      c.tasks = []
      c.agents = []
      if (c.working) notice(c, 'warn', 'The agent closed before finishing. Send a message to continue')
      c.working = false
      c.turnStart = null
      c.live = null
      break
    case 'result': {
      expireAsks(c)
      c.agents = c.agents.filter((a) => a.background)
      c.working = false
      c.turnStart = null
      c.live = null
      if (line.is_error && !c.stopped) {
        notice(c, 'bad', typeof line.result === 'string' && line.result ? line.result : 'The agent stopped with an error')
      }
      break
    }
    case 'fluw_long_chat':
      if (!c.warned) {
        c.warned = true
        notice(c, 'warn', `This chat passed ${formatTokens(Number(line.tokens))} tokens. Start a new chat to keep answers sharp`)
      }
      break
    case 'fluw_operator':
      notice(c, 'info', `Switched to ${line.label ?? line.operator}`)
      break
    case 'fluw_account': {
      const shown = accountText(line)
      if (!shown) break
      const last = c.items[c.items.length - 1]
      const explained = line.kind === 'freeAuto' || (line.kind !== 'back' && last?.kind === 'notice' && last.text.startsWith('Hit the '))
      if (explained && last?.kind === 'notice' && last.tone === 'bad') c.items.pop()
      notice(c, shown.tone, shown.text)
      if (line.kind === 'freeAuto' && !c.stopped) c.working = true
      break
    }
    case 'fluw_restored':
      notice(c, 'info', line.label ? `Files restored to before \u201c${line.label}\u201d` : 'Files restored')
      break
    case 'fluw_error':
    case 'fluw_notice':
      notice(c, 'bad', line.text ?? '', line.action === 'free' ? 'free' : undefined)
      break
    case 'fluw_setting':
      {
        const text = settingText(line.what, line.value)
        if (text) notice(c, 'info', text)
      }
      break
    case 'rate_limit_event': {
      const info = line.rate_limit_info
      if (info?.status === 'rejected') {
        notice(c, 'bad', `Hit the ${limitName(info.rateLimitType)} limit. Resets ${resetLabel(info.resetsAt)}`)
      }
      break
    }
    case 'system':
      if (line.subtype === 'api_retry') notice(c, 'info', `Retrying the request (attempt ${line.attempt})`)
      if (line.subtype === 'background_tasks_changed') c.tasks = backgroundTasks(line.tasks)
      onTask(c, line)
      if (line.subtype === 'task_notification' && !c.working) {
        c.working = true
        c.turnStart = Date.parse(line.written_at) || null
      }
      break
  }
}

import { describe, expect, it } from 'vitest'
import { empty, MODE_LABEL, pendingAsk, reduce } from './reduce'
import { SAMPLE_LINES } from './sample'
import type { Conversation, Tool } from './types'

const run = (...lines: object[]): Conversation => {
  const c = empty()
  for (const l of lines) reduce(c, l)
  return c
}
const assistant = (...content: object[]) => ({ type: 'assistant', message: { content } })
const toolUse = (name: string, id = 't1', input: object = {}) => ({ type: 'tool_use', id, name, input })
const toolResult = (content: unknown, is_error?: boolean) => ({
  type: 'user',
  message: { content: [{ type: 'tool_result', tool_use_id: 't1', content, is_error }] },
})
const ask = { type: 'control_request', request_id: 'r1', request: { subtype: 'can_use_tool', tool_name: 'Bash', input: { command: 'ls' } } }

describe('reduce', () => {
  it('sub-agent lines add only tool rows and leave the main thread alone', () => {
    const sub = (...content: object[]) => ({ ...assistant(...content), parent_tool_use_id: 'toolu_9' })
    const c = run(
      { type: 'fluw_user', text: 'go' },
      assistant({ type: 'tool_use', id: 'm', name: 'TodoWrite', input: { todos: [{ content: 'main', status: 'pending' }] } }),
      { type: 'stream_event', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: 'main live' } } },
      { type: 'stream_event', parent_tool_use_id: 'toolu_9', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: 'sub live' } } },
      sub(
        { type: 'text', text: 'sub text' },
        { type: 'thinking', thinking: 'sub thought' },
        { type: 'tool_use', id: 's', name: 'TodoWrite', input: { todos: [{ content: 'sub', status: 'pending' }] } },
        toolUse('Read', 's2'),
      ),
    )
    expect(c.live).toEqual({ text: 'main live', thinking: '' })
    expect(c.todos.map((t) => t.content)).toEqual(['main'])
    expect(c.items.map((i) => i.kind)).toEqual(['user', 'tool'])
  })
  it('result expires open asks', () => {
    const c = run(ask, { type: 'result' })
    expect(pendingAsk(c)).toBeNull()
  })
  it('fluw_notice adds a notice', () => {
    expect(run({ type: 'fluw_notice', text: 'Mode didn\'t change' }).items).toEqual([{ kind: 'notice', tone: 'bad', text: 'Mode didn\'t change' }])
  })
  it('turnStart follows the user line ts and clears when the turn ends', () => {
    expect(run({ type: 'fluw_user', text: 'a', ts: 1234 }).turnStart).toBe(1234)
    expect(run({ type: 'fluw_user', text: 'a' }).turnStart).toBeNull()
    expect(run({ type: 'fluw_user', text: 'a', ts: 5 }, { type: 'result' }).turnStart).toBeNull()
  })
  it('fluw_user adds the message and starts working', () => {
    const c = run({ type: 'fluw_user', text: 'hi', attachments: [] })
    expect(c.items).toEqual([{ kind: 'user', text: 'hi', attachments: [] }])
    expect(c.working).toBe(true)
  })

  it('accumulates live text and thinking, cleared by message_stop', () => {
    const delta = (d: object) => ({ type: 'stream_event', event: { type: 'content_block_delta', delta: d } })
    const c = run(delta({ type: 'text_delta', text: 'a' }), delta({ type: 'text_delta', text: 'b' }), delta({ type: 'thinking_delta', thinking: 'x' }))
    expect(c.live).toEqual({ text: 'ab', thinking: 'x' })
    reduce(c, { type: 'stream_event', event: { type: 'message_stop' } })
    expect(c.live).toBeNull()
  })

  it('assistant turns blocks into items and skips empty ones', () => {
    const c = run(
      { type: 'stream_event', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: 'a' } } },
      assistant({ type: 'text', text: 'hello' }, { type: 'text', text: '' }, { type: 'thinking', thinking: '  ' }, { type: 'thinking', thinking: 'hmm' }, toolUse('Read')),
    )
    expect(c.live).toBeNull()
    expect(c.items.map((i) => i.kind)).toEqual(['text', 'thinking', 'tool'])
    expect((c.items[2] as Tool).images).toEqual([])
  })

  it('TodoWrite replaces todos, fixes bad status, makes no item', () => {
    const c = run(assistant(toolUse('TodoWrite', 't1', { todos: [{ content: 'a', status: 'done' }, { content: 'b', status: 'completed' }] })))
    expect(c.items).toEqual([])
    expect(c.todos.map((t) => t.status)).toEqual(['pending', 'completed'])
  })

  it('Studio write tools add a warning notice', () => {
    const c = run(assistant(toolUse('mcp__roblox__execute_luau'), toolUse('mcp__roblox__multi_edit', 't2')))
    const notices = c.items.filter((i) => i.kind === 'notice')
    expect(notices).toEqual([
      { kind: 'notice', tone: 'warn', text: "Changed Studio with `execute_luau`. Fluw can't undo this, so check the place" },
      { kind: 'notice', tone: 'warn', text: "Changed Studio with `multi_edit`. Fluw can't undo this, so check the place" },
    ])
  })

  it('tool_result fills result from a string', () => {
    const c = run(assistant(toolUse('Read')), toolResult('out', false))
    expect(c.items[0]).toMatchObject({ result: 'out', error: false })
  })

  it('tool_result joins text blocks, flags errors and collects images', () => {
    const c = run(
      assistant(toolUse('Read')),
      toolResult([{ type: 'text', text: 'a' }, { type: 'text', text: 'b' }, { type: 'image', source: { type: 'base64', media_type: 'image/png', data: 'AAA' } }, { type: 'image', source: { type: 'base64', media_type: 'image/bmp', data: 'B' } }], true),
    )
    expect(c.items[0]).toMatchObject({ result: 'a\nb', error: true, images: ['data:image/png;base64,AAA'] })
  })

  it('tool_result without text falls back to JSON', () => {
    const c = run(assistant(toolUse('Read')), toolResult([{ type: 'other', v: 1 }]))
    expect((c.items[0] as Tool).result).toBe('[{"type":"other","v":1}]')
  })

  it('ignores interrupt text and string user content', () => {
    const c = run(
      { type: 'user', message: { content: [{ type: 'text', text: '[Request interrupted by user for tool use]' }] } },
      { type: 'user', message: { content: 'echo' } },
    )
    expect(c.items).toEqual([])
  })

  it('can_use_tool opens an ask and fluw_reply settles it', () => {
    const c = run(ask)
    expect(pendingAsk(c)).toMatchObject({ requestId: 'r1', tool: 'Bash', input: { command: 'ls' }, state: 'open' })
    reduce(c, { type: 'fluw_reply', requestId: 'r1', allow: true })
    expect(pendingAsk(c)).toBeNull()
    expect(c.items[0]).toMatchObject({ state: 'allowed' })
    const d = run(ask, { type: 'fluw_reply', requestId: 'r1', allow: false })
    expect(d.items[0]).toMatchObject({ state: 'denied' })
  })

  it('present_images opens a review card that keeps the pick after the answer', () => {
    const paths = ['D:/Art/gold-1.png', 'D:/Art/gold-2.png']
    const shown = { type: 'control_request', request_id: 'fluw-tool-3', request: { subtype: 'can_use_tool', tool_name: 'mcp__fluw__present_images', input: { title: 'Gold pack icon', paths, note: 'transparent' } } }
    const c = run(shown)
    expect(c.items).toEqual([{ kind: 'present', requestId: 'fluw-tool-3', model: false, title: 'Gold pack icon', paths, note: 'transparent', state: 'open' }])
    expect(pendingAsk(c)).toBeNull()
    const answer = { action: 'keep', picked: paths[0] }
    reduce(c, { type: 'fluw_reply', requestId: 'fluw-tool-3', allow: true, answer })
    expect(c.items[0]).toMatchObject({ state: 'answered', answer })
    expect(run(shown, { type: 'fluw_reply', requestId: 'fluw-tool-3', allow: false }).items[0]).toMatchObject({ state: 'expired' })
    expect(run(shown, { type: 'result' }).items[0]).toMatchObject({ state: 'expired' })
    const late = run(shown, { type: 'fluw_stopped' }, { type: 'fluw_reply', requestId: 'fluw-tool-3', allow: true, answer })
    expect(late.items[0]).toMatchObject({ state: 'answered', answer })
    expect(run({ ...shown, request_id: 'cli-1' }).items[0]).toMatchObject({ kind: 'ask', tool: 'mcp__fluw__present_images' })
  })

  it('present_model opens a model review card', () => {
    const c = run({ type: 'control_request', request_id: 'fluw-tool-9', request: { subtype: 'can_use_tool', tool_name: 'mcp__fluw__present_model', input: { title: 'Gold chest', path: 'D:/Art/chest.glb' } } })
    expect(c.items[0]).toEqual({ kind: 'present', requestId: 'fluw-tool-9', model: true, title: 'Gold chest', paths: ['D:/Art/chest.glb'], note: '', state: 'open' })
  })

  it('fluw_stopped expires asks and adds Stopped', () => {
    const c = run({ type: 'fluw_user', text: 'x' }, ask, { type: 'stream_event', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: 'a' } } }, { type: 'fluw_stopped' })
    expect(c.items[1]).toMatchObject({ state: 'expired' })
    expect(c.items[2]).toEqual({ kind: 'notice', tone: 'info', text: 'Stopped' })
    expect(c.working).toBe(false)
    expect(c.live).toBeNull()
  })

  it('fluw_exit warns only while working', () => {
    const c = run({ type: 'fluw_user', text: 'x' }, ask, { type: 'fluw_exit' })
    expect(c.items[1]).toMatchObject({ state: 'expired' })
    expect(c.items[2]).toEqual({ kind: 'notice', tone: 'warn', text: 'The agent closed before finishing. Send a message to continue' })
    expect(c.working).toBe(false)
    expect(run({ type: 'fluw_exit' }).items).toEqual([])
  })

  it('a free error carries the action that opens its settings', () => {
    const text = "Free models aren't running. Open Settings \u2192 Free models"
    expect(run({ type: 'fluw_error', text, action: 'free' }).items).toEqual([{ kind: 'notice', tone: 'bad', text, action: 'free' }])
    expect(run({ type: 'fluw_error', text }).items).toEqual([{ kind: 'notice', tone: 'bad', text }])
  })
  it('result ends the turn and reports errors', () => {
    const c = run({ type: 'fluw_user', text: 'x' }, { type: 'result', is_error: true, result: 'Boom' })
    expect(c.working).toBe(false)
    expect(c.items[1]).toEqual({ kind: 'notice', tone: 'bad', text: 'Boom' })
    expect(run({ type: 'result', is_error: true }).items[0]).toMatchObject({ text: 'The agent stopped with an error' })
    expect(run({ type: 'result', is_error: false }).items).toEqual([])
  })

  it('result error after Stopped adds nothing, even with text in between', () => {
    const c = run(
      { type: 'fluw_user', text: 'x' },
      { type: 'fluw_stopped' },
      assistant({ type: 'text', text: 'partial' }),
      { type: 'user', message: { content: [{ type: 'text', text: '[Request interrupted by user]' }] } },
      { type: 'result', is_error: true, result: 'x' },
    )
    expect(c.items.filter((i) => i.kind === 'notice')).toEqual([{ kind: 'notice', tone: 'info', text: 'Stopped' }])
    reduce(c, { type: 'fluw_user', text: 'again' })
    reduce(c, { type: 'result', is_error: true, result: 'Boom' })
    expect(c.items[c.items.length - 1]).toMatchObject({ tone: 'bad', text: 'Boom' })
  })

  it('unknown fluw_setting adds no notice', () => {
    expect(run({ type: 'fluw_setting', what: 'studio', value: 'x' }).items).toEqual([])
  })

  it('fluw_error and fluw_setting add notices', () => {
    const c = run(
      { type: 'fluw_error', text: 'spawn failed' },
      { type: 'fluw_setting', what: 'model', value: '' },
      { type: 'fluw_setting', what: 'model', value: 'opus' },
      { type: 'fluw_setting', what: 'mode', value: 'acceptEdits' },
      { type: 'fluw_setting', what: 'effort', value: '' },
      { type: 'fluw_setting', what: 'ultracode', value: true },
      { type: 'fluw_setting', what: 'ultracode', value: false },
    )
    expect(c.items.map((i) => (i as { text: string }).text)).toEqual([
      'spawn failed',
      'Model changed to the default',
      'Model changed to opus',
      'Mode changed to Edit automatically',
      'Effort changed to default',
      'Ultracode on',
      'Ultracode off',
    ])
    expect(MODE_LABEL).toEqual({ default: 'Manual', acceptEdits: 'Edit automatically', plan: 'Plan', auto: 'Auto' })
  })

  it('rejected rate limit adds a bad notice', () => {
    const c = run({ type: 'rate_limit_event', rate_limit_info: { status: 'rejected', rateLimitType: 'five_hour', resetsAt: 1800000000 } })
    expect(c.items[0]).toMatchObject({ tone: 'bad' })
    expect((c.items[0] as { text: string }).text).toMatch(/^Hit the five-hour limit\. Resets [A-Z][a-z]{2} \d\d:\d\d$/)
    expect(run({ type: 'rate_limit_event', rate_limit_info: { status: 'allowed' } }).items).toEqual([])
  })

  it('api_retry adds an info notice and unknown types are ignored', () => {
    const c = run({ type: 'system', subtype: 'api_retry', attempt: 2 }, { type: 'system', subtype: 'init' }, { type: 'whatever' })
    expect(c.items).toEqual([{ kind: 'notice', tone: 'info', text: 'Retrying the request (attempt 2)' }])
  })
})

describe('SAMPLE_LINES', () => {
  it('reduces to an open ask and three todos', () => {
    const c = run(...SAMPLE_LINES)
    expect(pendingAsk(c)).toMatchObject({ tool: 'Bash', input: { command: 'selene src/shared src/client' } })
    expect(c.todos).toHaveLength(3)
    expect(c.items.filter((i) => i.kind === 'tool' && i.name === 'Read')).toHaveLength(3)
    expect(c.live).toBeNull()
  })

  it('tracks background tasks and the turn a finished task starts', () => {
    const changed = (tasks: object[]) => ({ type: 'system', subtype: 'background_tasks_changed', tasks })
    let c = run(changed([{ task_id: 'b1', task_type: 'local_bash', description: 'Ping', start_time: 5 }]))
    expect(c.tasks).toEqual([{ id: 'b1', type: 'local_bash', description: 'Ping', start: 5 }])
    c = run(changed([{ task_id: 'b1' }]), { type: 'system', subtype: 'task_notification', written_at: '2026-12-16T18:28:23.308Z' }, changed([]))
    expect(c.tasks).toEqual([])
    expect(c.working).toBe(true)
    expect(c.turnStart).toBe(Date.parse('2026-12-16T18:28:23.308Z'))
    expect(run(changed([{ task_id: 'b1' }]), { type: 'fluw_exit' }).tasks).toEqual([])
  })

  it('follows each subagent from start to finish', () => {
    const at = '2026-12-16T18:41:47.437Z'
    const started = (id: string, background: boolean) => ({ type: 'system', subtype: 'task_started', task_id: id, tool_use_id: 't' + id, description: 'Scan ' + id, subagent_type: 'Explore', is_backgrounded: background, task_type: 'local_agent', written_at: at })
    const progress = { type: 'system', subtype: 'task_progress', task_id: 'fg', description: 'Reading D:\\Fluw\\package.json', usage: { total_tokens: 35018, tool_uses: 1 } }
    let c = run(started('fg', false), started('bg', true), { type: 'system', subtype: 'task_started', task_id: 'sh', task_type: 'local_bash', written_at: at }, progress)
    expect(c.agents.map((a) => a.id)).toEqual(['fg', 'bg'])
    expect(c.agents[0]).toEqual({ id: 'fg', type: 'Explore', description: 'Scan fg', background: false, start: Date.parse(at), activity: 'Reading D:\\Fluw\\package.json', tools: 1, tokens: 35018 })
    expect(run(started('fg', false), { type: 'system', subtype: 'task_updated', task_id: 'fg', patch: { status: 'completed' } }).agents).toEqual([])
    expect(run(started('fg', false), { type: 'system', subtype: 'task_notification', task_id: 'fg', written_at: at }).agents).toEqual([])
    expect(run(started('fg', false), started('bg', true), { type: 'result' }).agents.map((a) => a.id)).toEqual(['bg'])
    expect(run(started('bg', true), { type: 'fluw_exit' }).agents).toEqual([])
  })

  it('keeps the turn timer when a subagent finishes mid-turn', () => {
    const c = run({ type: 'fluw_user', text: 'go', ts: 100 }, { type: 'system', subtype: 'task_notification', task_id: 'fg', written_at: '2026-12-16T18:41:48.869Z' })
    expect(c.turnStart).toBe(100)
  })

  it('keeps the checkpoint on the user item', () => {
    const c = run({ type: 'fluw_user', text: 'go', checkpoint: 'abc' }, { type: 'fluw_user', text: 'again' })
    expect(c.items[0]).toMatchObject({ kind: 'user', checkpoint: 'abc' })
    expect('checkpoint' in c.items[1]).toBe(false)
  })

  it('turns fluw_restored into an info notice', () => {
    const c = run({ type: 'fluw_restored', to: 'abc', label: 'Add dash', files: 2 }, { type: 'fluw_restored', to: 'abc', label: '', files: 0 })
    expect(c.items[0]).toEqual({ kind: 'notice', tone: 'info', text: 'Files restored to before \u201cAdd dash\u201d' })
    expect(c.items[1]).toEqual({ kind: 'notice', tone: 'info', text: 'Files restored' })
  })
})

describe('long chat warning', () => {
  const mark = { type: 'fluw_long_chat', tokens: 1_500_000, ts: 9 }
  it('stays quiet without the mark', () => {
    const c = run({ type: 'fluw_user', text: 'hi' })
    expect(c.warned).toBe(false)
    expect(c.items.some((i) => i.kind === 'notice')).toBe(false)
  })
  it('the mark adds the warning once, also when the transcript is replayed', () => {
    const c = run(mark, mark)
    expect(c.items).toEqual([{ kind: 'notice', tone: 'warn', text: 'This chat passed 1.5M tokens. Start a new chat to keep answers sharp' }])
    expect(c.warned).toBe(true)
  })
})

describe('account notices', () => {
  const at = Date.UTC(2026, 11, 17, 19, 40) / 1000
  const hhmm = new Date(at * 1000).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', hour12: false })
  const texts = (...lines: object[]) => run(...lines).items.map((i) => (i.kind === 'notice' ? i.text : ''))
  it('says why the chat moved to the next account', () => {
    expect(texts({ type: 'fluw_account', kind: 'switched', from: 'Personal', to: 'Studio', hit: true, weekly: false, percent: 100, resetsAt: at })).toEqual([
      `Switched to Studio \u00b7 Personal hit its 5-hour limit, resets ${hhmm}`,
    ])
    expect(texts({ type: 'fluw_account', kind: 'switched', from: 'Personal', to: 'Studio', hit: false, weekly: true, percent: 90.4, resetsAt: null })).toEqual([
      'Switched to Studio \u00b7 Personal reached 90% of its weekly limit',
    ])
    expect(texts({ type: 'fluw_account', kind: 'switched', from: 'A', to: 'B', hit: true, weekly: false, percent: 100, resetsAt: null })).toEqual([
      'Switched to B \u00b7 A hit its 5-hour limit',
    ])
  })
  it('says when every account is out, on free models or waiting', () => {
    expect(texts({ type: 'fluw_account', kind: 'allOut', provider: 'Claude Code', free: true, resetsAt: at })).toEqual([
      `Every Claude Code account is at its limit. Continuing on free models until ${hhmm}`,
    ])
    const waiting = run({ type: 'fluw_account', kind: 'allOut', provider: 'Codex', free: false, resetsAt: at }).items[0]
    expect(waiting).toEqual({ kind: 'notice', tone: 'warn', text: `Every Codex account is at its limit. The first one resets at ${hhmm}` })
    expect(texts({ type: 'fluw_account', kind: 'allOut', provider: 'Codex', free: false, resetsAt: null })).toEqual([
      'Every Codex account is at its limit. The first one resets soon',
    ])
  })
  it('says when the chat is back on a paid account and ignores unknown kinds', () => {
    expect(texts({ type: 'fluw_account', kind: 'back', to: 'Personal' }, { type: 'fluw_account', kind: 'other' })).toEqual(['Back on Personal'])
  })
  it('says a fixed free model fell back to Auto, replaces its error and keeps working on the resend', () => {
    const error = { type: 'result', is_error: true, result: "There's an issue with the selected model (glm-5.3-flash)." }
    const c = run(error, { type: 'fluw_account', kind: 'freeAuto', model: 'glm-5.3-flash', name: 'GLM 5.3 Flash' })
    expect(c.items).toEqual([{ kind: 'notice', tone: 'info', text: "Switched to Auto: GLM 5.3 Flash isn't available" }])
    expect(c.working).toBe(true)
    expect(texts({ type: 'fluw_account', kind: 'freeAuto', model: 'kimi-k3', name: '' })).toEqual(["Switched to Auto: kimi-k3 isn't available"])
    expect(run({ type: 'fluw_stopped' }, { type: 'fluw_account', kind: 'freeAuto', model: 'm', name: 'M' }).working).toBe(false)
  })
  it('drops the red limit notice that the automatic switch explains', () => {
    const limit = { type: 'rate_limit_event', rate_limit_info: { status: 'rejected', rateLimitType: 'five_hour', resetsAt: 1796410800 } }
    const c = run(limit, { type: 'fluw_account', kind: 'switched', from: 'A', to: 'B', hit: true, weekly: false, percent: 100, resetsAt: null })
    expect(c.items).toHaveLength(1)
    expect(c.items[0]).toMatchObject({ tone: 'info' })
    expect(run(limit).items).toHaveLength(1)
    expect(run(limit, { type: 'fluw_account', kind: 'back', to: 'A' }).items).toHaveLength(2)
  })
})

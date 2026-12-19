import readline from 'node:readline'
import fs from 'node:fs'
import path from 'node:path'

const args = process.argv.slice(2)
const mode = args[args.indexOf('--permission-mode') + 1] || 'default'
const tmp = process.env.TMP || process.cwd()
const printed = args.includes('--no-session-persistence')
if (!printed) fs.writeFileSync(path.join(tmp, 'fake-args.json'), JSON.stringify({ args, pid: process.pid }))
if (!printed) fs.writeFileSync(path.join(tmp, 'fake-env.json'), JSON.stringify(Object.fromEntries(Object.entries(process.env).filter(([k]) => k.startsWith('ANTHROPIC_') || k.startsWith('CLAUDE_CODE_') || k === 'CLAUDE_CONFIG_DIR'))))

const out = (value) => process.stdout.write(JSON.stringify(value) + '\n')
const usage = { fake: { costUSD: 0.01, contextWindow: 200000 } }
const done = (extra = {}) => out({ type: 'result', subtype: 'success', is_error: false, model_usage_since_last_result: usage, ...extra })
const ok = (id, response = {}) => out({ type: 'control_response', response: { subtype: 'success', request_id: id, response } })
let timer = null
let asking = false
let model = (args.includes('--model') && args[args.indexOf('--model') + 1]) || process.env.ANTHROPIC_MODEL || ''

const API_ERRORS = {
  404: ['not_found_error', () => `There's an issue with the selected model (${model}). It may not exist or you may not have access to it.`],
  429: ['rate_limit_error', () => 'API Error: Request rejected (429) · All keys are paused by provider free limits. Try again later.'],
  401: ['authentication_error', () => 'Failed to authenticate. API Error: 401 Invalid API key'],
}

const textOf = (message) => {
  const content = message.content
  if (typeof content === 'string') return content
  return content.filter((b) => b.type === 'text').map((b) => b.text).join('\n')
}

const limitHit = (text) => {
  const found = /FAKE-LIMIT:(\S*)/.exec(text)
  if (!found || process.env.ANTHROPIC_BASE_URL) return false
  return found[1] === '*' || (process.env.CLAUDE_CONFIG_DIR ?? 'primary').includes(found[1])
}

const onUser = (message) => {
  const text = textOf(message)
  const gone = /FAKE-MODEL-GONE:(\d+)(!?)/.exec(text)
  if (gone && (gone[2] || model !== 'auto')) {
    const [kind, say] = API_ERRORS[gone[1]]
    const error = { is_api_error_message: true, api_error_status: Number(gone[1]), api_error_type: kind }
    out({ type: 'assistant', message: { model: '<synthetic>', content: [{ type: 'text', text: say() }] }, ...error })
    done({ is_error: true, result: say(), ...error })
  } else if (gone) {
    out({ type: 'assistant', message: { model, content: [{ type: 'text', text: `echo: ${text}` }] } })
    done()
  } else if (limitHit(text)) {
    out({ type: 'rate_limit_event', rate_limit_info: { status: 'rejected', rateLimitType: 'five_hour', resetsAt: Math.floor(Date.now() / 1000) + 3600 } })
    out({ type: 'assistant', message: { content: [{ type: 'text', text: "You've hit your limit" }] } })
    done({ subtype: 'error', is_error: true, result: "You've hit your limit" })
  } else if (text.includes('LATE-LIMIT') && !process.env.ANTHROPIC_BASE_URL) {
    out({ type: 'assistant', message: { content: [{ type: 'text', text: `echo: ${text}` }] } })
    done()
    out({ type: 'rate_limit_event', rate_limit_info: { status: 'rejected', rateLimitType: 'five_hour', resetsAt: Math.floor(Date.now() / 1000) + 3600 } })
  } else if (text.includes('write')) {
    const file = /write to (\S+)/.exec(text)?.[1] ?? 'a.txt'
    out({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 't1', name: 'Write', input: { file_path: file, content: 'one\ntwo' } }] } })
    asking = true
    out({ type: 'control_request', request_id: 'r1', request: { subtype: 'can_use_tool', tool_name: 'Write', input: { file_path: file, content: 'one\ntwo' }, tool_use_id: 't1' } })
  } else if (text.includes('slow')) {
    timer = setInterval(() => out({ type: 'stream_event', event: { type: 'content_block_delta' } }), 50)
  } else {
    out({ type: 'assistant', message: { content: [{ type: 'text', text: `echo: ${text}` }] } })
    done()
  }
}

const onControl = (line) => {
  const { request_id: id, request } = line
  if (request.subtype === 'initialize') {
    ok(id, {
      models: [
        { value: 'default', displayName: 'Default' },
        { value: 'opus', displayName: 'Opus', description: 'Big', supportedEffortLevels: ['low', 'high'] },
        { value: 'haiku', displayName: 'Haiku', description: 'Small' },
      ],
      commands: [
        { name: 'compact', description: 'Compact', builtin: true },
        { name: 'revisar', description: 'Review' },
      ],
    })
    out({ type: 'system', subtype: 'init', session_id: 's-1', model: 'claude-fake', permissionMode: mode })
  } else if (request.subtype === 'interrupt') {
    ok(id)
    if (asking) {
      asking = false
      done({ subtype: 'error_during_execution', is_error: true })
    }
    if (timer) {
      clearInterval(timer)
      timer = null
      done({ subtype: 'error_during_execution', is_error: true })
    }
  } else if (request.subtype === 'get_usage') {
    const file = path.join(tmp, 'fake-five')
    const five = fs.existsSync(file) ? Number(fs.readFileSync(file, 'utf8')) : 10
    ok(id, { subscription_type: 'max', rate_limits: { five_hour: { utilization: five, resets_at: new Date(Date.now() + 3600e3).toISOString() } } })
  } else if (request.subtype === 'set_model') {
    fs.appendFileSync(path.join(tmp, 'fake-models.txt'), `${request.model}\n`)
    model = request.model
    ok(id)
  } else if (request.subtype === 'set_permission_mode') {
    ok(id, { mode: request.mode })
  } else {
    ok(id)
  }
}

if (printed) {
  process.stdin.resume()
  process.stdin.on('end', () => out({ type: 'result', is_error: false, result: process.env.ANTHROPIC_BASE_URL ? 'Summary from the router.' : 'Summary from a paid account' }))
} else readline.createInterface({ input: process.stdin }).on('line', (raw) => {
  if (!raw.trim()) return
  const line = JSON.parse(raw)
  if (line.type === 'user') onUser(line.message)
  else if (line.type === 'control_request') onControl(line)
  else if (line.type === 'control_response' && line.response.request_id === 'r1' && line.response.response.behavior === 'allow') {
    asking = false
    out({ type: 'user', message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 't1', content: 'ok' }] } })
    done()
  }
})

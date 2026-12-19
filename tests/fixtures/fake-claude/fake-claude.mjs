import { appendFileSync, writeFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { join } from 'node:path'

const usageMode = process.env.FAKE_USAGE ?? ''
if (usageMode === 'mudo') setInterval(() => {}, 1000)

if (process.env.TMP) {
  writeFileSync(join(process.env.TMP, 'fake-args.json'), JSON.stringify(process.argv.slice(2)))
  if (process.env.CLAUDE_CONFIG_DIR) writeFileSync(join(process.env.TMP, 'fake-config-dir.txt'), process.env.CLAUDE_CONFIG_DIR)
}

const send = (msg) => process.stdout.write(`${JSON.stringify(msg)}\n`)

const planUsage = () => ({
  session: {},
  subscription_type: 'max',
  rate_limits_available: true,
  behaviors: null,
  rate_limits: {
    five_hour: process.env.FAKE_FIVE
      ? { utilization: Number(process.env.FAKE_FIVE), resets_at: new Date(Date.now() + 3600e3).toISOString() }
      : { utilization: 41, resets_at: '2026-12-04T19:00:00Z' },
    seven_day: { utilization: 85, resets_at: '2026-12-08T12:00:00Z' },
    model_scoped: [{ display_name: 'Fable', utilization: 100, resets_at: null }],
  },
})

const printed = () => {
  let input = ''
  process.stdin.on('data', (chunk) => (input += chunk))
  process.stdin.on('end', () => {
    if (process.env.FAKE_PRINT_HANG) return setInterval(() => {}, 1000)
    if (process.env.FAKE_PRINT_ERROR) return send({ type: 'result', is_error: true, result: process.env.FAKE_PRINT_ERROR })
    const text = process.env.FAKE_PRINT ?? input
    send({ type: 'stream_event', event: { type: 'content_block_delta', delta: { type: 'text_delta', text } } })
    send({ type: 'result', is_error: false, result: text })
  })
}

if (process.argv[2] === 'mcp' && process.argv[3] === 'get') {
  if (process.env.FAKE_MCP_HANG) setInterval(() => {}, 1000)
  else process.stdout.write(`${process.argv[4]}:\n  Scope: User config\n  Status: ${process.env.FAKE_MCP_STATUS}\n  Type: http\n  URL: https://example.test/mcp\n  Headers:\n    Authorization: Bearer SECRET-${'x'.repeat(100000)}\n`)
} else if (process.argv.includes('--no-session-persistence')) printed()
else createInterface({ input: process.stdin }).on('line', (raw) => {
  if (process.env.FAKE_STDIN) appendFileSync(process.env.FAKE_STDIN, `${raw}\n`)
  let msg
  try {
    msg = JSON.parse(raw)
  } catch {
    return
  }
  if (msg.type !== 'control_request') return
  const reply = (response) => send({ type: 'control_response', response: { subtype: 'success', request_id: msg.request_id, response } })
  if (msg.request?.subtype === 'initialize') reply({ commands: [], models: [] })
  else if (msg.request?.subtype === 'get_usage' && usageMode !== 'mudo') reply(planUsage())
})

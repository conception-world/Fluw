import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

if (process.argv[2] === '--version') {
  process.stdout.write('codex-cli 0.169.1\n')
  process.exit(0)
}

if (process.argv.slice(2).join(' ') === 'mcp list --json') {
  if (process.env.CODEX_HOME) writeFileSync(join(process.env.TMP, 'fake-codex-home.txt'), process.env.CODEX_HOME)
  const entry = (name, auth_status) => ({ name, enabled: true, transport: { type: 'streamable_http', url: 'https://example.test/mcp', http_headers: { Authorization: `Bearer SECRET-${'x'.repeat(50000)}` } }, auth_status })
  await new Promise((done) => process.stdout.write(JSON.stringify([entry('blender', 'unsupported'), entry('meshy', process.env.FAKE_MCP_AUTH)], null, 2), done))
  process.exit(0)
}

const send = (msg) => process.stdout.write(`${JSON.stringify(msg)}\n`)
const mode = process.env.FAKE_USAGE ?? ''
if (mode === 'mudo') setInterval(() => {}, 1000)
const span = (usedPercent, windowDurationMins, resetsAt) => ({ usedPercent, windowDurationMins, resetsAt })
const snapshot = {
  limitId: 'codex',
  limitName: null,
  normalModelSlug: null,
  primary: span(25, 300, 1796410800),
  secondary: span(60, 10080, 1796785200),
  credits: null,
  individualLimit: null,
  spendControlReached: null,
  planType: 'plus',
  rateLimitReachedType: null,
}
let ready = false
const home = process.env.CODEX_HOME
const rollouts = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? rollouts(join(dir, e.name)) : [join(dir, e.name)]))
const rolloutOf = (thread) => {
  if (!home || !existsSync(join(home, 'sessions'))) return null
  return rollouts(join(home, 'sessions')).find((f) => f.includes('rollout-') && f.includes(thread)) ?? null
}
const limitHit = (text) => {
  const found = /FAKE-LIMIT:(\S*)/.exec(text)
  return !!found && (found[1] === '*' || (home ?? 'primary').includes(found[1]))
}
const inlineReply = (text) => {
  const swap = /FAKE-INLINE:(\S+)=>(\S+)/.exec(text)
  const block = /Current excerpt:\n(`{3,})[^\n]*\n([\s\S]*?)\n\1/.exec(text)
  return swap && block ? `Pronto.\n\n\`\`\`\n${block[2].replaceAll(swap[1], swap[2])}\n\`\`\`\n` : null
}

createInterface({ input: process.stdin }).on('line', (raw) => {
  if (process.env.FAKE_STDIN) appendFileSync(process.env.FAKE_STDIN, `${raw}\n`)
  let msg
  try {
    msg = JSON.parse(raw)
  } catch {
    return
  }
  if (msg.method === 'initialize') {
    ready = true
    return send({ id: msg.id, result: { userAgent: 'codex-falso/0.0.0' } })
  }
  if (msg.method === 'thread/resume' && home) {
    const file = rolloutOf(msg.params.threadId)
    if (!file || readFileSync(file, 'utf8').includes('CORRUPT')) {
      return send({ id: msg.id, error: { code: -32600, message: `no rollout found for thread id ${msg.params.threadId}` } })
    }
  }
  if (msg.method === 'thread/start' && home) {
    const day = join(home, 'sessions', '2026', '12', '17')
    mkdirSync(day, { recursive: true })
    writeFileSync(join(day, 'rollout-2026-12-17T10-00-00-thread-falso.jsonl'), 'started\n')
  }
  if (msg.method === 'thread/start' || msg.method === 'thread/resume') return send({ id: msg.id, result: { thread: { id: 'thread-falso' } } })
  if (msg.method === 'skills/list') {
    const skill = (name, description, pluginId, enabled = true) => ({
      name,
      description,
      shortDescription: description,
      path: `C:/skills/${name}/SKILL.md`,
      scope: 'user',
      enabled,
      pluginId,
    })
    const skills = [skill('makeui', 'Builds screens in Figma', null), skill('brainstorming', 'Explores the idea', 'teamkit'), skill('hidden', 'Not shown', null, false)]
    return send({ id: msg.id, result: { data: [{ cwd: msg.params?.cwds?.[0] ?? '', skills, errors: [] }] } })
  }
  if (msg.id === 'aprovar-1' && msg.result) {
    const allowed = msg.result.decision === 'accept'
    if (allowed) writeFileSync(join(process.cwd(), 'novo.luau'), 'return {}\n')
    send({ method: 'item/completed', params: { threadId: 'thread-falso', turnId: 'turno-1', item: { type: 'agentMessage', id: 'msg-1', text: allowed ? 'Pronto.' : 'Sem permissão.' } } })
    return send({ method: 'turn/completed', params: { threadId: 'thread-falso', turn: { id: 'turno-1', status: 'completed' } } })
  }
  if (msg.method === 'turn/start' && msg.params.input.some((i) => i.type === 'text' && i.text.includes('FAKE-APROVAR'))) {
    send({ id: msg.id, result: { turn: { id: 'turno-1', status: 'inProgress' } } })
    return send({ id: 'aprovar-1', method: 'item/fileChange/requestApproval', params: { threadId: 'thread-falso', turnId: 'turno-1', itemId: 'mudanca-1', reason: null } })
  }
  if (msg.method === 'turn/start' && limitHit(msg.params.input.map((i) => i.text ?? '').join('\n'))) {
    send({ id: msg.id, result: { turn: { id: 'turno-1', status: 'inProgress' } } })
    const reset = Math.floor(Date.now() / 1000) + 3600
    return send({
      method: 'account/rateLimits/updated',
      params: { rateLimits: { ...snapshot, primary: span(100, 300, reset), rateLimitReachedType: 'rate_limit_reached' } },
    })
  }
  if (msg.method === 'turn/start') {
    const base = (p) => String(p).split(/[\\/]/).pop()
    const kinds = msg.params.input
      .map((i) => (i.type === 'text' ? `text:${i.text}` : i.type === 'skill' ? `skill:${i.name}` : `${i.type}:${base(i.path)}`))
      .join(' | ')
    const inline = inlineReply(msg.params.input.map((i) => i.text ?? '').join('\n'))
    send({ id: msg.id, result: { turn: { id: 'turno-1', status: 'inProgress' } } })
    send({ method: 'item/completed', params: { threadId: 'thread-falso', turnId: 'turno-1', item: { type: 'agentMessage', id: 'msg-1', text: inline ?? `Entrada: ${kinds}` } } })
    const said = msg.params.input.filter((i) => i.type === 'text').map((i) => i.text).join('\n')
    if (said.includes('FAKE-RESUMO')) {
      const text = said.includes('[fluw-summary]')
        ? 'Feito no Codex.\n\n[fluw-summary]\nRespondi pelo Codex.\nNada falta.\nNão testei.\n[/fluw-summary]'
        : 'Feito no Codex sem pedido de resumo.'
      send({ method: 'item/completed', params: { threadId: 'thread-falso', turnId: 'turno-1', item: { type: 'agentMessage', id: 'msg-2', text } } })
    }
    if (msg.params.input.some((i) => i.type === 'text' && i.text.includes('PLANO?'))) {
      const plan = [
        { step: 'Ler o pedido', status: 'completed' },
        { step: 'Montar a tela', status: 'inProgress' },
        { step: 'Conferir', status: 'pending' },
      ]
      send({ method: 'turn/plan/updated', params: { threadId: 'thread-falso', turnId: 'turno-1', explanation: null, plan } })
    }
    return send({ method: 'turn/completed', params: { threadId: 'thread-falso', turn: { id: 'turno-1', status: 'completed' } } })
  }
  if (msg.method === 'model/list') {
    const model = (id, displayName, description, efforts, extra = {}) => ({
      id,
      model: id,
      displayName,
      description,
      hidden: false,
      isDefault: false,
      supportedReasoningEfforts: efforts.map((reasoningEffort) => ({ reasoningEffort, description: reasoningEffort })),
      defaultReasoningEffort: efforts[0],
      inputModalities: ['text', 'image'],
      ...extra,
    })
    const data = [
      model('gpt-falso-sol', 'Sol Falso', 'O padrão do Codex falso', ['low', 'medium', 'high'], { isDefault: true }),
      model('gpt-falso-astra', 'Astra Falso', 'Pensa mais', ['minimal', 'low', 'medium', 'high', 'xhigh']),
      model('gpt-falso-oculto', 'Oculto Falso', 'Não aparece', ['low'], { hidden: true }),
    ]
    return send({ id: msg.id, result: { data, nextCursor: null } })
  }
  if (msg.method !== 'account/rateLimits/read' || mode === 'mudo') return
  if (!ready) return send({ id: msg.id, error: { code: -32600, message: 'Not initialized' } })
  if (mode === 'sem-plano') {
    return send({ id: msg.id, error: { code: -32600, message: 'usage unavailable', data: { reason: 'usageUnavailable' } } })
  }
  send({
    id: msg.id,
    result: { ordinaryUsageAllowed: true, rateLimits: snapshot, rateLimitsByLimitId: { codex: snapshot }, rateLimitResetCredits: null, accountId: null, rateLimitUpsell: null },
  })
})

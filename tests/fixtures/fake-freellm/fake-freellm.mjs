import { existsSync } from 'node:fs'
import { createServer } from 'node:http'
import { dirname, join } from 'node:path'

const port = Number(process.env.PORT)
const host = process.env.HOST || '127.0.0.1'
const dir = process.env.FREEAPI_DB_PATH ? dirname(process.env.FREEAPI_DB_PATH) : process.cwd()

if (existsSync(join(dir, 'fail'))) {
  console.error('fatal: cannot start freellmapi-' + 'b'.repeat(48))
  process.exit(1)
}

const session = 'session-' + Math.random().toString(16).slice(2)
const unified = 'freellmapi-' + 'a'.repeat(48)
const providers = [
  { platform: 'groq', name: 'Groq', kind: 'chat', supportsChat: true, keyless: false },
  { platform: 'google', name: 'Google AI Studio', kind: 'chat', supportsChat: true, keyless: false },
  { platform: 'nvidia', name: 'NVIDIA NIM', kind: 'chat', supportsChat: true, keyless: false },
  { platform: 'aihorde', name: 'AI Horde', kind: 'chat', supportsChat: true, keyless: true },
  { platform: 'speech', name: 'Speech', kind: 'audio', supportsChat: false, keyless: false },
]
const keys = [{ id: 1, platform: 'aihorde', label: '', maskedKey: '****ey', keyless: true, monthlyRequestCap: 0, monthlyUsage: { requests: 0 } }]
const catalog = [
  { modelDbId: 1, platform: 'groq', modelId: 'glm-5.3-flash', displayName: 'GLM 5.3 Flash (Groq)', priority: 1, enabled: true },
  { modelDbId: 2, platform: 'google', modelId: 'glm-5.3-flash', displayName: 'GLM 5.3 Flash', priority: 2, enabled: true },
  { modelDbId: 3, platform: 'aihorde', modelId: 'hermes-4-70b', displayName: 'Hermes 4 70B', priority: 3, enabled: true },
  { modelDbId: 4, platform: 'nvidia', modelId: 'z-ai/glm-5.3-flash', displayName: 'GLM 5.3 Flash (NV)', priority: 4, enabled: true },
  { modelDbId: 5, platform: 'nvidia', modelId: 'deepseek-ai/deepseek-v4-flash', displayName: 'DeepSeek V4 Flash (NV)', priority: 5, enabled: true },
  { modelDbId: 6, platform: 'groq', modelId: 'llama-3.3-70b', displayName: 'Llama 3.3 70B', priority: 6, enabled: true },
  { modelDbId: 7, platform: 'nvidia', modelId: 'minimaxai/minimax-m3.1-flash', displayName: 'MiniMax M3.1 Flash', priority: 7, enabled: true },
]
const nvidiaServes = 'bigcode/starcoder2-15b fastino/gliner2-pii google/gemma-3-12b-it google/gemma-3-4b-it minimaxai/minimax-m3.1-flash moonshotai/kimi-k3.1-pro nvidia/ai-synthetic-video-detector nvidia/cosmos-reason2-8b nvidia/embed-qa-4 nvidia/ising-calibration-1.5-31b nvidia/llama-3.1-nemoguard-8b-topic-control nvidia/llama-3.1-nemotron-safety-guard-8b-v3 nvidia/llama-3.2-nemoretriever-1b-vlm-embed-v1 nvidia/llama-3.2-nv-embedqa-1b-v1 nvidia/nemotron-3-nano-omni-30b-a3b-reasoning nvidia/nemotron-3-ultra-550b-a55b nvidia/nemotron-3.5-bolt-e4b nvidia/nemotron-3.5-decision-8b nvidia/nemotron-3.5-embed-1b nvidia/nemotron-3.5-embed-8b nvidia/nemotron-3.5-lightning-30b-a3b nvidia/nemotron-3.5-super-vl-120b-a12b nvidia/nv-embedqa-mistral-7b-v2 nvidia/nvclip nvidia/riva-translate-4b-instruct-v2 perplexity-ai/pplx-decider-v1.3 poolside/laguna-xs-2.1 qwen/qwen4-35b-a3b snowflake/arctic-embed-l stepfun-ai/step-5-preview thinkingmachines/inkling-2-mini thinkingmachines/inkling-2-small z-ai/glm-5.3-flash'.split(' ')
const kindOf = (id) => {
  for (const token of id.toLowerCase().split(/[^a-z0-9]+/)) {
    if (/^embed(ding)?s?$/.test(token)) return 'embedding'
    if (/video/.test(token)) return 'video'
  }
  return undefined
}
const strip = (name) => {
  let s = name.trim()
  let prev
  do {
    prev = s
    s = s.replace(/\s*\([^()]*\)\s*$/, '').trim().replace(/\s+free$/i, '').trim()
  } while (s !== prev)
  return s
}
const groupKey = (name) => strip(name).toLowerCase().replace(/[\s\-_]+/g, ' ').trim()
const slug = (label) => label.toLowerCase().replace(/[^a-z0-9.\s-]/g, '').trim().replace(/\s+/g, '-').replace(/-+/g, '-').replace(/^-+|-+$/g, '') || 'model'
const groups = () => {
  const map = new Map()
  for (const row of catalog) {
    const key = groupKey(row.displayName)
    if (!map.has(key)) map.set(key, [])
    map.get(key).push(row)
  }
  const out = new Map()
  for (const [key, members] of map) {
    const rep = [...members].sort((a, b) => strip(a.displayName).length - strip(b.displayName).length || a.modelDbId - b.modelDbId)[0]
    out.set(key, { label: strip(rep.displayName), id: slug(strip(rep.displayName)) })
  }
  return out
}
const routing = { strategy: 'balanced' }
const nvidiaDown = () => existsSync(join(dir, 'nvidia-down'))
const scope = (url) => url.trim().replace(/\/+$/, '')
const keyCount = (row) =>
  row.platform === 'custom' ? keys.filter((k) => k.platform === 'custom' && scope(k.baseUrl) === row.endpointScope).length : keys.filter((k) => k.platform === row.platform).length
const fallback = () => {
  const g = groups()
  return [...catalog]
    .sort((a, b) => a.priority - b.priority)
    .map((r) => {
      const group = g.get(groupKey(r.displayName))
      const key = keys.find((k) => k.id === r.keyId)
      return { ...r, canonicalId: group.id, groupLabel: group.label, keyCount: keyCount(r), endpointScope: r.endpointScope ?? null, keyLabel: key?.label ?? null }
    })
}
const shown = ({ secret, ...key }) => key
let nextId = 2
let nextModel = 8
let map = { default: 'x', opus: 'x', sonnet: 'x', haiku: 'x' }
let requests = 0

const mask = (key) => `${key.slice(0, 4)}...${key.slice(-4)}`

const read = (req) =>
  new Promise((resolve) => {
    let text = ''
    req.on('data', (c) => (text += c))
    req.on('end', () => {
      try {
        resolve(text ? JSON.parse(text) : {})
      } catch {
        resolve({})
      }
    })
  })

const send = (res, status, body) => {
  res.writeHead(status, { 'content-type': 'application/json' })
  res.end(JSON.stringify(body))
}

createServer(async (req, res) => {
  const url = new URL(req.url, 'http://x')
  const path = url.pathname
  if (path === '/livez') return send(res, 200, { status: 'ok' })
  if (path === '/readyz') return send(res, keys.length > 1 ? 200 : 503, { status: 'not ready' })
  if (path === '/__crash') {
    console.error('boom: exploded freellmapi-' + 'b'.repeat(48))
    process.exit(1)
  }
  if (path === '/__env') {
    const e = process.env
    return send(res, 200, {
      HOST: e.HOST,
      NODE_ENV: e.NODE_ENV,
      FREEAPI_DESKTOP: e.FREEAPI_DESKTOP,
      IMAGE_NORMALIZE: e.IMAGE_NORMALIZE,
      FREEAPI_VERSION: e.FREEAPI_VERSION,
      CUSTOM_MODEL_SYNC_INTERVAL_MS: e.CUSTOM_MODEL_SYNC_INTERVAL_MS,
      CATALOG_SYNC_DISABLED: e.CATALOG_SYNC_DISABLED,
      keyLength: (e.ENCRYPTION_KEY || '').length,
      dbPath: e.FREEAPI_DB_PATH,
    })
  }
  if (path === '/api/auth/desktop-session' && req.method === 'POST') return send(res, 200, { token: session })
  if (path.startsWith('/api/')) {
    if (req.headers.authorization !== `Bearer ${session}`) return send(res, 401, { error: { message: 'unauthorized' } })
    if (path === '/api/keys/providers') return send(res, 200, { providers })
    if (path === '/api/keys' && req.method === 'GET') return send(res, 200, keys.map(shown))
    if (path === '/api/fallback' && req.method === 'GET') return send(res, 200, fallback())
    if (path === '/api/fallback' && req.method === 'PUT') {
      for (const entry of await read(req)) {
        const row = catalog.find((r) => r.modelDbId === entry.modelDbId)
        if (row) Object.assign(row, { priority: entry.priority, enabled: entry.enabled })
      }
      return send(res, 200, { success: true })
    }
    if (path === '/api/fallback/routing') {
      if (req.method === 'PUT') Object.assign(routing, await read(req))
      return send(res, 200, routing)
    }
    const reveal = path.match(/^\/api\/keys\/(\d+)\/reveal$/)
    if (reveal && req.method === 'POST') {
      const key = keys.find((k) => k.id === Number(reveal[1]))
      return key?.secret ? send(res, 200, { key: key.secret }) : send(res, 404, { error: { message: 'Key not found' } })
    }
    if (path === '/api/keys/custom/discover-models' && req.method === 'POST') {
      const body = await read(req)
      const endpoint = keys.find((k) => k.platform === 'custom' && k.id === body.keyId)
      const secret = body.apiKey ?? endpoint?.secret
      if (scope(body.baseUrl ?? endpoint?.baseUrl ?? '') !== 'https://integrate.api.nvidia.com/v1') return send(res, 400, { error: { message: 'unknown endpoint' } })
      if (nvidiaDown()) return send(res, 502, { error: { message: `Model discovery failed: fetch failed for ${secret}` } })
      if (!keys.some((k) => k.platform === 'nvidia' && k.secret === secret)) return send(res, 401, { error: { message: 'upstream refused the key', type: 'upstream_error' } })
      const taken = new Set(catalog.filter((r) => r.platform === 'custom').map((r) => r.modelId))
      const models = nvidiaServes.map((id) => ({ id, ownedBy: null, ...(kindOf(id) ? { kind: kindOf(id) } : {}), registered: taken.has(id) }))
      return send(res, 200, { baseUrl: 'https://integrate.api.nvidia.com/v1', keyId: endpoint?.id ?? null, models, total: models.length })
    }
    if (path === '/api/keys/custom' && req.method === 'POST') {
      const body = await read(req)
      let endpoint = keys.find((k) => k.platform === 'custom' && (k.id === body.keyId || (body.baseUrl && scope(k.baseUrl) === scope(body.baseUrl))))
      if (!endpoint) {
        if (!body.apiKey) return send(res, 400, { error: { message: 'model or models is required to register a new endpoint' } })
        endpoint = { id: nextId++, platform: 'custom', baseUrl: scope(body.baseUrl), label: body.label ?? '', maskedKey: mask(body.apiKey), keyless: false, secret: body.apiKey, monthlyRequestCap: 0, monthlyUsage: { requests: 0 } }
        keys.push(endpoint)
      }
      const top = Math.max(0, ...catalog.map((r) => r.priority))
      let created = 0
      for (const m of body.models ?? []) {
        const modelId = typeof m === 'string' ? m : m.model
        if (catalog.some((r) => r.platform === 'custom' && r.modelId === modelId)) continue
        catalog.push({ modelDbId: nextModel++, platform: 'custom', modelId, displayName: m.displayName ?? modelId, priority: top + 1 + created, enabled: true, keyId: endpoint.id, endpointScope: endpoint.baseUrl })
        created++
      }
      return send(res, 201, { success: true, keyId: endpoint.id, created })
    }
    if (path === '/api/keys' && req.method === 'POST') {
      const body = await read(req)
      if (!body.key || body.key.length < 8) return send(res, 400, { error: { message: `Invalid key ${body.key}` } })
      const entry = { id: nextId++, platform: body.platform, label: body.label ?? '', maskedKey: mask(body.key), keyless: false, secret: body.key, monthlyRequestCap: 500, monthlyUsage: { requests: 12 } }
      keys.push(entry)
      return send(res, 201, shown(entry))
    }
    const one = path.match(/^\/api\/keys\/(\d+)$/)
    if (one && req.method === 'PATCH') {
      const key = keys.find((k) => k.id === Number(one[1]))
      if (!key) return send(res, 404, { error: { message: 'Key not found' } })
      const body = await read(req)
      if (body.key) Object.assign(key, { secret: body.key, maskedKey: mask(body.key) })
      return send(res, 200, { success: true })
    }
    if (one && req.method === 'DELETE') {
      const at = keys.findIndex((k) => k.id === Number(one[1]))
      if (at < 0) return send(res, 404, { error: { message: 'not found' } })
      const [gone] = keys.splice(at, 1)
      if (gone.platform === 'custom') for (let i = catalog.length - 1; i >= 0; i--) if (catalog[i].keyId === gone.id) catalog.splice(i, 1)
      return send(res, 200, { success: true })
    }
    if (path === '/api/settings/api-key') return send(res, 200, { apiKey: unified })
    if (path === '/api/settings/anthropic-map') {
      if (req.method === 'PUT') map = (await read(req)) || map
      return send(res, 200, { map })
    }
    if (path === '/api/analytics/summary') return send(res, 200, { totalRequests: requests + 7 })
    if (path === '/api/analytics/requests') return send(res, 200, { total: 3, rows: [{ attemptCount: 1 }, { attemptCount: 2 }, { attemptCount: 3 }] })
    return send(res, 404, { error: { message: 'no route' } })
  }
  if (path === '/v1/messages' && req.method === 'POST') {
    requests++
    res.writeHead(200, { 'content-type': 'text/event-stream' })
    const event = (name, data) => res.write(`event: ${name}\ndata: ${JSON.stringify({ type: name, ...data })}\n\n`)
    event('message_start', { message: { id: 'msg_fake', type: 'message', role: 'assistant', model: 'auto', content: [], usage: { input_tokens: 3, output_tokens: 0 } } })
    event('content_block_start', { index: 0, content_block: { type: 'text', text: '' } })
    event('content_block_delta', { index: 0, delta: { type: 'text_delta', text: 'Hello from the free pool' } })
    event('content_block_stop', { index: 0 })
    event('message_delta', { delta: { stop_reason: 'end_turn' }, usage: { output_tokens: 6 } })
    event('message_stop', {})
    return res.end()
  }
  send(res, 404, { error: { message: 'no route' } })
}).listen(port, host)

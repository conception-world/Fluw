import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

const STUDIOS = [
  { id: 'studio-outra', name: 'Outra place', mode: 'Edit', persistedToCloud: true, placeId: 111 },
  { id: 'studio-teste', name: 'Place do teste', mode: 'Play', persistedToCloud: true, placeId: 4242 },
]

let reads = 0

const ROOT = process.env.FAKE_STUDIO_ROOT ?? ''
const STATE = join(ROOT, '.git', 'fake-studio')
const readState = (name) => {
  try {
    return readFileSync(join(STATE, name), 'utf8')
  } catch {
    return null
  }
}
const writeState = (name, value) => {
  mkdirSync(STATE, { recursive: true })
  writeFileSync(join(STATE, name), value)
}
const modeOf = (studio) => (ROOT && studio.id === 'studio-teste' ? readState('mode') ?? studio.mode : studio.mode)

function scripts() {
  const map = new Map()
  let tree
  try {
    tree = JSON.parse(readFileSync(join(ROOT, 'sourcemap.json'), 'utf8'))
  } catch {
    return map
  }
  const walk = (node, path) => {
    const file = node.filePaths?.find((f) => /\.luau?$/i.test(f))
    if (file && path && !map.has(path)) map.set(path, file.replace(/\\/g, '/'))
    for (const child of node.children ?? []) walk(child, path ? `${path}.${child.name}` : child.name)
  }
  walk(tree, '')
  return map
}

function sourceOf(file) {
  const disk = existsSync(join(ROOT, file)) ? readFileSync(join(ROOT, file), 'utf8') : null
  if (JSON.parse(readState('stale') ?? '[]').includes(file)) return '-- stale'
  if (!JSON.parse(readState('frozen') ?? '[]').includes(file)) return disk
  const key = `seen-${Buffer.from(file).toString('hex')}`
  const seen = readState(key)
  if (seen !== null) return seen === '\u0000' ? null : seen
  writeState(key, disk ?? '\u0000')
  return disk
}

const OUTPUT = {
  'studio-outra': () => 'Linha de outra place',
  'studio-teste': () => [
    ...Array.from({ length: 40 }, (_, i) => `Carregando ${i}`),
    '[Yeet] plugin loaded v0.6.2',
    'Olá Player1',
    "Players.Player1.PlayerScripts.Hello:4: attempt to index nil with 'Name'",
    'Stack Begin',
    "Script 'Players.Player1.PlayerScripts.Hello', Line 4",
    'Stack End',
    `Infinite yield possible on 'ReplicatedStorage:WaitForChild("Remotes")'`,
    'Stack Begin',
    "Script 'Players.Player1.PlayerScripts.Hello', Line 2",
    'Stack End',
    "Workspace.Lixo.Script:1: Expected identifier when parsing expression, got ')'",
    `Tick ${reads}`,
    ...(ROOT && readState('errors') ? readState('errors').split('\n') : []),
  ].join('\n'),
}

const TOOLS = new Set(['list_roblox_studios', 'get_console_output', 'execute_luau', 'start_stop_play'])

const send = (msg) => process.stdout.write(`${JSON.stringify(msg)}\n`)
const reply = (id, result) => send({ jsonrpc: '2.0', id, result })
const text = (value, isError = false) => ({ content: [{ type: 'text', text: value }], isError })
const record = (line) => {
  if (process.env.FAKE_STUDIO_CALLS) appendFileSync(process.env.FAKE_STUDIO_CALLS, `${line}\n`)
}

createInterface({ input: process.stdin }).on('line', (line) => {
  let msg
  try {
    msg = JSON.parse(line)
  } catch {
    return
  }
  if (msg.id === undefined) return
  if (msg.method === 'initialize') {
    return reply(msg.id, { protocolVersion: msg.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: 'fake-studio-mcp', version: '0' } })
  }
  if (msg.method !== 'tools/call') return send({ jsonrpc: '2.0', id: msg.id, error: { code: -32601, message: `método desconhecido: ${msg.method}` } })
  const { name, arguments: args = {} } = msg.params
  record(args.studio_id ? `${name} ${args.studio_id}` : name)
  if (process.env.FAKE_STUDIO_DIE === name) process.exit(1)
  if (!TOOLS.has(name)) return reply(msg.id, text(`ferramenta proibida no teste: ${name}`, true))
  if (name === 'list_roblox_studios') return reply(msg.id, text(JSON.stringify({ studios: STUDIOS.map((s) => ({ ...s, mode: modeOf(s) })) })))
  if (name === 'start_stop_play') {
    if (args.studio_id !== 'studio-teste') return reply(msg.id, text('studio_id desconhecido', true))
    writeState('mode', args.is_start ? 'Play' : 'Edit')
    return reply(msg.id, text(args.is_start ? 'Started play' : 'Stopped play'))
  }
  if (name === 'execute_luau') {
    if (!OUTPUT[args.studio_id]) return reply(msg.id, text('studio_id desconhecido', true))
    const printed = /^print\((".*")\)$/s.exec(String(args.code))
    if (printed) {
      mkdirSync(STATE, { recursive: true })
      appendFileSync(join(STATE, 'errors'), `\n${JSON.parse(printed[1])}`)
      return reply(msg.id, text(''))
    }
    if (String(args.code).includes('JSONDecode')) {
      const paths = JSON.parse(/\[==\[([\s\S]*?)\]==\]/.exec(args.code)[1])
      const index = scripts()
      const out = paths.map((p) => {
        const file = index.get(p.join('.'))
        const source = file ? sourceOf(file) : null
        return { found: source !== null, source: source ?? '' }
      })
      return reply(msg.id, text(JSON.stringify(out)))
    }
    return reply(msg.id, text(process.env.FAKE_STUDIO_OTHERS ?? '0'))
  }
  const out = OUTPUT[args.studio_id]
  if (!out) return reply(msg.id, text('studio_id desconhecido', true))
  reads++
  reply(msg.id, text(out()))
})

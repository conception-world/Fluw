import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { WebSocketServer } from 'ws'

const root = process.argv[2]
let options = {}
try {
  options = JSON.parse(readFileSync(join(root, '.fake-yeet.json'), 'utf8'))
} catch {}
const mode = options.mode || ''
const token = 'ab'.repeat(16)
const sleep = (ms) => new Promise((done) => setTimeout(done, ms))

const yeetDir = join(root, '.yeet')
const mark = (name, text = String(Date.now())) => {
  mkdirSync(yeetDir, { recursive: true })
  writeFileSync(join(yeetDir, name), text)
}

if (mode === 'silent') {
  setInterval(() => {}, 1000)
} else if (mode === 'die') {
  console.error(options.error || 'Error: load default.project.json')
  process.exit(options.code ?? 1)
} else {
  const lockFile = join(yeetDir, 'daemon.lock')
  if (options.lock) {
    if (existsSync(lockFile)) {
      console.error(`Error: another yeet-daemon is already serving ${root} (pid 1, port 2). Stop it, or connect to it, instead of starting a second one; this daemon exits without touching .yeet/`)
      process.exit(1)
    }
    mark('daemon.lock')
  }
  const server = new WebSocketServer({ host: '127.0.0.1', port: 0 })

  server.on('listening', async () => {
    mark('editor', process.env.YEET_EDITOR ?? '')
    console.log(`\u001b[32m INFO\u001b[0m yeet-daemon starting`)
    const lines = options.lines || 0
    for (let i = 0; i < lines; i++) console.log(`line ${i}`)
    if (options.bigLine) console.log('x'.repeat(options.bigLine))
    const delay = options.delayMs || 0
    const every = options.progressEveryMs || 0
    const started = Date.now()
    let scanned = 0
    while (Date.now() - started < delay) {
      await sleep(every || delay)
      if (every) console.log(`yeet-progress: scanned ${(scanned += 7)} files`)
    }
    if (!options.noToken) {
      mark('auth-token', token)
      console.log(`yeet-auth-token: ${token}`)
    }
    console.log(`yeet-port: ${server.address().port}`)
    if (options.tickMs) setInterval(() => console.log(`tick ${process.pid}`), options.tickMs)
    if (options.exitAfterMs) setTimeout(() => process.exit(options.exitCode ?? 0), options.exitAfterMs)
  })

  server.on('connection', (ws) => {
    ws.on('message', (data) => {
      let msg
      try {
        msg = JSON.parse(String(data))
      } catch {
        return
      }
      if (msg.type === 'hello' && msg.role === 'extension') {
        if (mode === 'reject' || (options.strictToken && msg.auth_token !== token))
          ws.send(JSON.stringify({ type: 'auth_rejected', reason: 'auth token mismatch' }))
        else if (!options.legacy) ws.send(JSON.stringify({ type: 'auth_ok' }))
        else if (options.legacyFrameAfterMs) setTimeout(() => ws.send(JSON.stringify({ type: 'log', message: 'hi' })), options.legacyFrameAfterMs)
        return
      }
      if (msg.type === 'shutdown') {
        mark('fake-shutdown')
        console.log(' INFO shutdown: requested by the extension')
        setTimeout(() => {
          mark('fake-flushed')
          rmSync(lockFile, { force: true })
          process.exit(0)
        }, options.shutdownMs ?? 50)
        return
      }
      if (msg.type !== 'hello') {
        console.log(`got ${msg.type}`)
        return
      }
      if (msg.role !== 'discover') return
      ws.send(
        JSON.stringify({
          type: 'daemon_info',
          daemon_id: 'fake',
          project_name: 'fake',
          project_root: root,
          port: server.address().port,
          daemon_version: '0.6.2',
          plugin_connected: !existsSync(join(root, '.git', 'fake-yeet-unplugged')),
        }),
      )
    })
  })
}

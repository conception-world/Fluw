import { execFileSync, execSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const NODE = { version: '26.15.1', sha256: 'b1ace379282a421fdd144e7b4b6870bec23daba268f8919e3405b307d7c5500e' }
const windows = process.platform === 'win32'
const vendor = resolve('vendor/freellmapi')
const out = resolve('src-tauri/resources/freellm')
const run = (args) => execSync(`npm ${args.join(' ')}`, { cwd: vendor, stdio: 'inherit' })

async function nodeExe() {
  const cached = resolve(`node_modules/.cache/fluw-node/node-v${NODE.version}.exe`)
  const sum = (file) => createHash('sha256').update(readFileSync(file)).digest('hex')
  if (existsSync(cached) && sum(cached) === NODE.sha256) return cached
  const url = `https://nodejs.org/dist/v${NODE.version}/win-x64/node.exe`
  console.log(`Downloading ${url}`)
  const reply = await fetch(url)
  if (!reply.ok) throw new Error(`Node download failed: ${reply.status}`)
  const bytes = Buffer.from(await reply.arrayBuffer())
  const got = createHash('sha256').update(bytes).digest('hex')
  if (got !== NODE.sha256) throw new Error(`node.exe checksum mismatch: ${got}`)
  mkdirSync(resolve('node_modules/.cache/fluw-node'), { recursive: true })
  writeFileSync(cached, bytes)
  return cached
}

if (!existsSync(join(vendor, 'package-lock.json'))) {
  console.error(`FreeLLMAPI not found at ${vendor}.`)
  process.exit(1)
}

run(['ci', '--ignore-scripts', '-w', 'server', '-w', 'shared'])
const node = windows ? await nodeExe() : null
if (node && !process.env.npm_execpath) throw new Error('Run this with npm run freellm')
if (node) execFileSync(node, [process.env.npm_execpath, 'rebuild', 'better-sqlite3'], { cwd: vendor, stdio: 'inherit' })
else run(['rebuild', 'better-sqlite3'])

const esbuildPath = createRequire(join(vendor, 'package.json')).resolve('esbuild')
const { build } = await import(pathToFileURL(esbuildPath).href)

mkdirSync(out, { recursive: true })
for (const entry of readdirSync(out)) if (entry !== '.gitkeep') rmSync(join(out, entry), { recursive: true, force: true })
await build({
  entryPoints: [join(vendor, 'server/src/index.ts')],
  bundle: true,
  platform: 'node',
  format: 'esm',
  target: 'node20',
  outfile: join(out, 'server.mjs'),
  external: ['better-sqlite3', 'sharp'],
  banner: { js: "import { createRequire as __createRequire } from 'node:module'; const require = __createRequire(import.meta.url);" },
  logLevel: 'warning',
})

const modules = join(vendor, 'node_modules')
for (const name of ['better-sqlite3', 'bindings', 'file-uri-to-path']) {
  cpSync(join(modules, name), join(out, 'node_modules', name), {
    recursive: true,
    filter: (src) => !/[\\/](deps|src|test|docs)([\\/]|$)/.test(src.slice(join(modules, name).length)),
  })
}
cpSync(join(vendor, 'VERSION'), join(out, 'VERSION'))
cpSync(join(vendor, 'LICENSE'), join(out, 'LICENSE'))

if (node) {
  const embedded = join(out, 'node.exe')
  cpSync(node, embedded)
  execFileSync(embedded, ['-e', "new (require('./node_modules/better-sqlite3'))(':memory:').prepare('select 1').get()"], { cwd: out, stdio: 'inherit' })
  console.log(`Embedded Node ${NODE.version}`)
}

const size = (dir) =>
  readdirSync(dir, { withFileTypes: true }).reduce((sum, e) => sum + (e.isDirectory() ? size(join(dir, e.name)) : statSync(join(dir, e.name)).size), 0)
console.log(`FreeLLMAPI bundled into ${out} (${(size(out) / 1048576).toFixed(1)} MB)`)

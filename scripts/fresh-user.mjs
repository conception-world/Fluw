import { spawn } from 'node:child_process'
import { mkdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const root = join(tmpdir(), 'fluw-fresh-user')
const dirs = { FLUW_DATA_DIR: join(root, 'data'), CLAUDE_CONFIG_DIR: join(root, 'claude'), CODEX_HOME: join(root, 'codex') }

rmSync(root, { recursive: true, force: true })
for (const dir of Object.values(dirs)) mkdirSync(dir, { recursive: true })

console.log(`Fluw starts as a brand-new user, with its data and the Claude Code and Codex sign-ins in ${root}`)
console.log('Your usual accounts, settings and recent projects are not touched. Run this again to start over.')

spawn('npm', ['run', 'tauri', 'dev'], { env: { ...process.env, ...dirs }, stdio: 'inherit', shell: true }).on('exit', (code) => process.exit(code ?? 0))

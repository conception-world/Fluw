import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

const repo = process.env.YEET_REPO || resolve('../Yeet')
const crate = join(repo, 'yeet-daemon')
if (!existsSync(join(crate, 'Cargo.toml'))) {
  console.error(`yeet-daemon not found at ${crate}. Set YEET_REPO to your Yeet checkout.`)
  process.exit(1)
}
execFileSync('cargo', ['build', '--release'], { cwd: crate, stdio: 'inherit' })
const triple = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (\S+)$/m)?.[1]
if (!triple) {
  console.error('Could not read the host target from rustc -vV.')
  process.exit(1)
}
const ext = process.platform === 'win32' ? '.exe' : ''
const out = resolve('src-tauri/binaries')
mkdirSync(out, { recursive: true })
const target = join(out, `yeet-daemon-${triple}${ext}`)
copyFileSync(join(crate, 'target', 'release', `yeet-daemon${ext}`), target)
console.log(`yeet-daemon copied to ${target}`)

import { execFileSync } from 'node:child_process'
import { mkdirSync } from 'node:fs'
import { join } from 'node:path'

const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const SIZES = '720x480,800x600,1024x640,1366x768,1920x1080,2560x1440,900x1400'
const [, , url, out, sizes = SIZES] = process.argv

if (!url || !out) {
  console.error('usage: node scripts/shots.mjs <url> <outDir> [WxH,...]')
  process.exit(1)
}

mkdirSync(out, { recursive: true })
for (const size of sizes.split(',')) {
  const [w, h] = size.split('x')
  const file = join(out, `${size}.png`)
  execFileSync(EDGE, ['--headless=new', '--disable-gpu', '--hide-scrollbars', '--virtual-time-budget=4000', `--window-size=${w},${h}`, `--screenshot=${file}`, url], { stdio: 'ignore' })
  console.log(file)
}

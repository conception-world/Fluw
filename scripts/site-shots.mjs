import { spawn, execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync, existsSync } from 'node:fs'
import { tmpdir, userInfo } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { chromium } from 'playwright-core'

const ROOT = join(tmpdir(), 'fluw-site')
const PROJECT = join(ROOT, 'SkyObby')
const LOGINS = join(tmpdir(), 'fluw-fresh-user')
const PORT = 9333
const OUT = resolve('docs/img')
const SHOWN_ROOT = 'D:\\Games'

const files = {
  'default.project.json': JSON.stringify({ name: 'SkyObby', tree: { $className: 'DataModel', ReplicatedStorage: { Shared: { $path: 'src/shared' } }, ServerScriptService: { Server: { $path: 'src/server' } }, StarterPlayer: { StarterPlayerScripts: { Client: { $path: 'src/client' } } } } }, null, 2) + '\n',
  'README.md': '# SkyObby\n\nA floating obby: climb the islands, hit checkpoints, beat your best time.\n\n- `src/server` checkpoints and timers\n- `src/client` the HUD\n- `src/shared` formatting helpers\n',
  'src/shared/Format.luau': `--!strict
local Format = {}

function Format.time(seconds: number): string
\tlocal minutes = math.floor(seconds / 60)
\treturn string.format("%d:%05.2f", minutes, seconds - minutes * 60)
end

function Format.stage(stage: number, total: number): string
\treturn string.format("Stage %d / %d", stage, total)
end

return Format
`,
  'src/server/Checkpoints.server.luau': `--!strict
local Players = game:GetService("Players")
local CollectionService = game:GetService("CollectionService")

local reached: { [Player]: number } = {}

local function onTouched(checkpoint: BasePart, hit: BasePart)
\tlocal player = Players:GetPlayerFromCharacter(hit.Parent)
\tif not player then
\t\treturn
\tend
\tlocal stage = checkpoint:GetAttribute("Stage") :: number
\tif stage > (reached[player] or 0) then
\t\treached[player] = stage
\t\tplayer:SetAttribute("Stage", stage)
\tend
end

for _, checkpoint in CollectionService:GetTagged("Checkpoint") do
\tcheckpoint.Touched:Connect(function(hit)
\t\tonTouched(checkpoint, hit)
\tend)
end

Players.PlayerRemoving:Connect(function(player)
\treached[player] = nil
end)
`,
  'src/client/Hud.client.luau': `--!strict
local Players = game:GetService("Players")
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local Format = require(ReplicatedStorage.Shared.Format)

local player = Players.LocalPlayer
local gui = player:WaitForChild("PlayerGui"):WaitForChild("Hud")
local label = gui:WaitForChild("Stage") :: TextLabel

local function refresh()
\tlabel.Text = Format.stage(player:GetAttribute("Stage") or 0, 24)
end

player:GetAttributeChangedSignal("Stage"):Connect(refresh)
refresh()
`,
  'Workspace/Notes/Level ideas.md': '- Island 4: moving platforms over the waterfall\n- Island 7: wind that pushes you off the bridge\n- Secret stage behind the [[Roadmap]] lighthouse\n\n## Rewards\n\n| Stage | Reward |\n|---|---|\n| 8 | Trail |\n| 16 | Glider |\n| 24 | Gold crown |\n',
  'Workspace/Kanban/Roadmap.md': '---\n\nkanban-plugin: board\n\n---\n\n## To do\n\n- [ ] Timer leaderboard\n- [ ] Glider reward at stage 16\n\n\n## Doing\n\n- [ ] Moving platforms on island 4 [[Level ideas]]\n\n\n## Done\n\n- [x] Checkpoints\n- [x] Stage counter on the HUD\n\n\n%% kanban:settings\n```\n{"kanban-plugin":"board"}\n```\n%%\n',
  'Workspace/Canvas/Level flow.canvas': JSON.stringify({ nodes: [
    { id: 'a', type: 'text', text: '## Spawn island\nTutorial jumps', x: 0, y: 0, width: 240, height: 110 },
    { id: 'b', type: 'text', text: '## Waterfall\nMoving platforms', x: 340, y: -80, width: 240, height: 110 },
    { id: 'c', type: 'text', text: '## Wind bridge\nPush zones', x: 340, y: 120, width: 240, height: 110 },
    { id: 'd', type: 'text', text: '## Summit\nGold crown', x: 680, y: 20, width: 240, height: 110, color: '4' },
  ], edges: [
    { id: 'e1', fromNode: 'a', fromSide: 'right', toNode: 'b', toSide: 'left' },
    { id: 'e2', fromNode: 'a', fromSide: 'right', toNode: 'c', toSide: 'left' },
    { id: 'e3', fromNode: 'b', fromSide: 'right', toNode: 'd', toSide: 'left' },
    { id: 'e4', fromNode: 'c', fromSide: 'right', toNode: 'd', toSide: 'left' },
  ] }, null, 2) + '\n',
}

const write = (path, text) => {
  const full = join(PROJECT, path)
  mkdirSync(dirname(full), { recursive: true })
  writeFileSync(full, text)
}

function makeProject() {
  rmSync(ROOT, { recursive: true, force: true })
  const git = (...args) => execFileSync('git', args, { cwd: PROJECT, env: { ...process.env, GIT_AUTHOR_NAME: 'Sky Dev', GIT_AUTHOR_EMAIL: 'dev@skyobby.test', GIT_COMMITTER_NAME: 'Sky Dev', GIT_COMMITTER_EMAIL: 'dev@skyobby.test' } })
  const steps = [
    ['Start SkyObby', ['default.project.json', 'README.md', 'src/shared/Format.luau']],
    ['Add checkpoints', ['src/server/Checkpoints.server.luau']],
    ['Show the stage on the HUD', ['src/client/Hud.client.luau', 'Workspace/Notes/Level ideas.md', 'Workspace/Kanban/Roadmap.md', 'Workspace/Canvas/Level flow.canvas']],
  ]
  mkdirSync(PROJECT, { recursive: true })
  git('init', '-q', '-b', 'main')
  for (const [message, paths] of steps) {
    for (const p of paths) write(p, files[p])
    git('add', '-A')
    git('commit', '-q', '-m', message)
  }
  write('README.md', files['README.md'] + '\nBest time so far: 4:12.30\n')
}

function launch(fresh) {
  if (!fresh) makeProject()
  const data = join(ROOT, fresh ? 'fresh-data' : 'data')
  rmSync(data, { recursive: true, force: true })
  mkdirSync(data, { recursive: true })
  writeFileSync(join(data, 'recent.json'), JSON.stringify([{ path: PROJECT, name: 'SkyObby', opened: Math.floor(Date.now() / 1000), yeet: false }], null, 2))
  if (fresh) for (const dir of ['fresh-claude', 'fresh-codex']) mkdirSync(join(ROOT, dir), { recursive: true })
  else if (!existsSync(join(LOGINS, 'claude'))) console.log(`No signed-in agents in ${LOGINS}: run npm run fresh-user once and sign in`)
  const env = {
    ...process.env,
    FLUW_DATA_DIR: data,
    CLAUDE_CONFIG_DIR: fresh ? join(ROOT, 'fresh-claude') : join(LOGINS, 'claude'),
    CODEX_HOME: fresh ? join(ROOT, 'fresh-codex') : join(LOGINS, 'codex'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
  }
  const overlay = join(ROOT, 'shots.conf.json')
  writeFileSync(overlay, JSON.stringify({ identifier: 'dev.fluw.shots' }))
  spawn('npm', ['run', 'tauri', 'dev', '--', '--config', `"${overlay}"`], { env, stdio: 'inherit', shell: true }).on('exit', (code) => process.exit(code ?? 0))
}

const scrubbers = [
  [new RegExp(ROOT.replace(/[\\/]/g, '[\\\\/]').replace(/[.*+?^${}()|]/g, '\\$&'), 'gi'), SHOWN_ROOT],
  [new RegExp(`([A-Z]:[\\\\/]Users[\\\\/])${userInfo().username}`, 'gi'), '$1you'],
  [/[\w.+•*…-]+@[\w-]+\.[\w.]+/g, 'you@example.com'],
  [new RegExp(userInfo().username, 'g'), 'you'],
]

async function scrub(page) {
  await page.evaluate((rules) => {
    const fix = (text) => rules.reduce((t, [source, flags, to]) => t.replace(new RegExp(source, flags), to), text)
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const next = fix(node.nodeValue)
      if (next !== node.nodeValue) node.nodeValue = next
    }
    for (const el of document.querySelectorAll('input, textarea')) {
      const next = fix(el.value)
      if (next !== el.value) el.value = next
    }
    for (const el of document.querySelectorAll('[title]')) el.title = fix(el.title)
  }, scrubbers.map(([re, to]) => [re.source, re.flags, to]))
}

const pause = (page, ms = 600) => page.waitForTimeout(ms)

async function palette(page, label) {
  await page.keyboard.press('Control+Shift+P')
  await pause(page, 300)
  await page.keyboard.type(label)
  await pause(page, 300)
  const none = await page.getByText('No matching commands').count()
  await page.keyboard.press(none ? 'Escape' : 'Enter')
  await pause(page)
}

async function view(page, name) {
  const button = page.getByRole('navigation', { name: 'Views' }).getByRole('button', { name, exact: true })
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
  await pause(page)
}

async function settings(page, section) {
  const nav = page.locator('.settings a', { hasText: new RegExp(`^${section}`) })
  if (!(await page.locator('.settings').count())) await page.keyboard.press('Control+Comma')
  await pause(page)
  await nav.first().click()
  await pause(page, 900)
}

async function open(page, file) {
  await page.keyboard.press('Control+P')
  await pause(page, 300)
  await page.keyboard.type(file)
  await pause(page, 500)
  await page.keyboard.press('Enter')
  await pause(page, 1500)
}

const click = async (page, name) => {
  await page.getByRole('button', { name }).first().click()
  await pause(page)
}

const recipes = {
  home: { window: 'home', run: async () => {} },
  chat: { run: async (page) => {
    await view(page, 'Chats')
    await page.getByText(/^In src\/shared\/Format\.luau/).first().click()
    await pause(page, 1000)
  } },
  'chat-operator': { run: async (page) => { await click(page, /^Operator/) } },
  'chat-model': { run: async (page) => { await click(page, /^Model:/) } },
  'chat-mode': { run: async (page) => { await click(page, /^Mode:/) } },
  review: { run: async (page) => {
    await click(page, 'More')
    await page.getByRole('menuitem', { name: 'Review changes' }).click()
    await pause(page, 1200)
  } },
  editor: { run: async (page) => { await view(page, 'Files'); await open(page, 'Checkpoints'); await pause(page, 2500) } },
  preview: { run: async (page) => { await palette(page, 'Close all'); await view(page, 'Files'); await open(page, 'README'); await page.keyboard.press('Control+Shift+V'); await pause(page, 1200) } },
  palette: { run: async (page) => {
    await page.keyboard.press('Control+Shift+P')
    await pause(page, 500)
  } },
  search: { run: async (page) => {
    await view(page, 'Search')
    await page.getByPlaceholder('Search', { exact: true }).fill('Format')
    await page.keyboard.press('Enter')
    await pause(page, 1200)
  } },
  terminal: { run: async (page) => {
    await page.keyboard.press('Control+Shift+Backquote')
    await pause(page, 2500)
    await page.keyboard.type('cls; git log --oneline')
    await page.keyboard.press('Enter')
    await pause(page, 1500)
  } },
  git: { run: async (page) => { await view(page, 'Git'); await pause(page, 800) } },
  studio: { run: async (page) => { await click(page, /^Studio/) } },
  'yeet-guide': { run: async (page) => { await palette(page, 'Yeet: Set up'); await pause(page, 800) } },
  note: { run: async (page) => { await palette(page, 'Close all'); await view(page, 'Workspace'); await page.getByText('Level ideas', { exact: true }).first().click(); await pause(page, 1200) } },
  kanban: { after: (page) => page.keyboard.press('Control+Alt+B'), run: async (page) => { await page.keyboard.press('Control+Alt+B'); await palette(page, 'Close all'); await view(page, 'Workspace'); await page.getByText('Roadmap', { exact: true }).first().click(); await pause(page, 1200) } },
  canvas: { after: (page) => page.keyboard.press('Control+Alt+B'), run: async (page) => { await page.keyboard.press('Control+Alt+B'); await palette(page, 'Close all'); await view(page, 'Workspace'); await page.getByText('Level flow', { exact: true }).first().click(); await pause(page, 1500) } },
  tonight: { run: async (page) => { await view(page, 'Tonight') } },
  usage: { run: async (page) => { await click(page, /usage/) } },
  'settings-accounts': { run: async (page) => { await settings(page, 'Accounts') } },
  'settings-free': { run: async (page) => { await settings(page, 'Free models') } },
  'settings-auto': { run: async (page) => { await settings(page, 'Auto') } },
  'settings-integrations': { run: async (page) => { await settings(page, 'Integrations') } },
  'settings-shortcuts': { run: async (page) => { await settings(page, 'Shortcuts') } },
}

async function pageFor(browser, which) {
  const projectOf = async (p) => p.evaluate(() => window.__FLUW_PROJECT__ ?? null).catch(() => null)
  const all = () => browser.contexts().flatMap((c) => c.pages())
  const tagged = await Promise.all(all().map(async (p) => ({ p, project: await projectOf(p) })))
  const homePage = tagged.find((t) => !t.project)?.p
  const project = tagged.find((t) => t.project?.endsWith('SkyObby'))?.p
  if (which === 'home') {
    if (homePage) return homePage
    throw new Error('Home is not open')
  }
  if (project) return project
  if (!homePage) throw new Error('Fluw has no open window')
  await homePage.getByText('SkyObby', { exact: true }).click()
  for (let i = 0; i < 40; i++) {
    await new Promise((r) => setTimeout(r, 500))
    for (const p of all()) if ((await projectOf(p))?.endsWith('SkyObby')) return p
  }
  throw new Error('The SkyObby window did not open')
}

async function shoot(names, snapping = false) {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`)
  mkdirSync(OUT, { recursive: true })
  for (const name of names) {
    const recipe = snapping ? { run: async () => {} } : recipes[name]
    if (!recipe) throw new Error(`No recipe named ${name}. Known: ${Object.keys(recipes).join(', ')}`)
    const page = await pageFor(browser, recipe.window)
    await page.bringToFront()
    if (!snapping) {
      await page.keyboard.press('Escape')
      await page.keyboard.press('Escape')
      await pause(page, 300)
    }
    await recipe.run(page)
    await scrub(page)
    await pause(page, 300)
    await page.screenshot({ path: join(OUT, `${name}.png`) })
    await recipe.after?.(page)
    console.log(`docs/img/${name}.png`)
  }
}

const [, , first, ...rest] = process.argv
if (first === 'launch') launch(rest[0] === 'fresh')
else if (first === 'all') await shoot(Object.keys(recipes)).then(() => process.exit(0))
else if (first === 'snap') await shoot(rest, true).then(() => process.exit(0))
else if (first) await shoot([first, ...rest]).then(() => process.exit(0))
else console.log('usage: node scripts/site-shots.mjs launch [fresh] | all | snap <name> | <recipe…>')

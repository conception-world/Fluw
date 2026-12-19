import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { inTauri, listenHere, project, sample } from '../lib/ipc'
import type { NightItem, NightReport } from '../chat/types'
import { allowedKeys } from '../lib/keys'

export type AllOut = 'free' | 'wait'
export type NightSettings = { start: string; ceiling: number; hours: number }
export type Appearance = { zoom: number; codeSize: number }
export type EditorPrefs = { tabSize: number; wordWrap: boolean; shell: string }
export type Settings = {
  switchAt: { fiveHour: number; weekly: number }
  whenAllOut: AllOut
  freeFluwTasks: boolean
  warnTokens: number
  freeFavorites: string[]
  mirrorAgents: boolean
  night: NightSettings
  appearance: Appearance
  editor: EditorPrefs
  shortcuts: Record<string, string | null>
}

export const ZOOM = { min: 80, max: 150 }
export const CODE_SIZE = { min: 11, max: 20 }
export const TAB_SIZE = { min: 1, max: 8 }

export const DEFAULT_SETTINGS: Settings = {
  switchAt: { fiveHour: 100, weekly: 100 },
  whenAllOut: 'wait',
  freeFluwTasks: true,
  warnTokens: 1_500_000,
  freeFavorites: [],
  mirrorAgents: false,
  night: { start: '23:00', ceiling: 80, hours: 8 },
  appearance: { zoom: 100, codeSize: 13 },
  editor: { tabSize: 4, wordWrap: false, shell: '' },
  shortcuts: {},
}

const COMMAND_ID = /^[\w.-]{1,64}$/

export function tidyShortcuts(raw: unknown): Record<string, string | null> {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {}
  return Object.fromEntries(Object.entries(raw).filter(([id, keys]) => COMMAND_ID.test(id) && (keys === null || allowedKeys(keys))).slice(0, 200))
}

const within = (value: unknown, range: { min: number; max: number }, fallback: number): number =>
  Number.isInteger(value) && (value as number) >= range.min && (value as number) <= range.max ? (value as number) : fallback

export function tidySettings(raw: Partial<Settings>): Settings {
  const base = { ...DEFAULT_SETTINGS, ...raw }
  const appearance: Partial<Appearance> = raw.appearance ?? {}
  const editor: Partial<EditorPrefs> = raw.editor ?? {}
  const shell = typeof editor.shell === 'string' && !/[\r\n\0]/.test(editor.shell) ? editor.shell : DEFAULT_SETTINGS.editor.shell
  return {
    ...base,
    appearance: {
      zoom: within(appearance.zoom, ZOOM, DEFAULT_SETTINGS.appearance.zoom),
      codeSize: within(appearance.codeSize, CODE_SIZE, DEFAULT_SETTINGS.appearance.codeSize),
    },
    editor: {
      tabSize: within(editor.tabSize, TAB_SIZE, DEFAULT_SETTINGS.editor.tabSize),
      wordWrap: typeof editor.wordWrap === 'boolean' ? editor.wordWrap : DEFAULT_SETTINGS.editor.wordWrap,
      shell,
    },
    shortcuts: tidyShortcuts(raw.shortcuts),
  }
}

let fake: Settings = DEFAULT_SETTINGS

export const settingsGet = (): Promise<Settings> => (inTauri ? invoke<Settings>('settings_get') : Promise.resolve(fake)).then(tidySettings)

export const settingsSet = (settings: Settings): Promise<Settings> =>
  (inTauri ? invoke<Settings>('settings_set', { settings: tidySettings(settings) }) : Promise.resolve((fake = tidySettings(settings)))).then(tidySettings)

export type GitIdentity = { name: string; email: string }
export type GhState = 'missing' | 'signedIn' | 'signedOut' | 'unknown'
export type Shell = { name: string; path: string }

let fakeIdentity: GitIdentity = { name: 'Preview user', email: '' }

export const gitInstalled = (): Promise<boolean> => (inTauri ? invoke('git_installed') : Promise.resolve(true))

export const gitIdentityGet = (): Promise<GitIdentity> => (inTauri ? invoke('git_identity_get') : Promise.resolve(fakeIdentity))

export const gitIdentitySet = (name: string, email: string): Promise<GitIdentity> =>
  inTauri ? invoke('git_identity_set', { name, email }) : Promise.resolve((fakeIdentity = { name: name.trim(), email: email.trim() }))

export const ghStatus = (): Promise<GhState> => (inTauri ? invoke('gh_status') : Promise.resolve((sample('gh') as GhState | null) ?? 'signedOut'))

export const shellsList = (): Promise<Shell[]> =>
  inTauri
    ? invoke('shells_list')
    : Promise.resolve([
        { name: 'PowerShell 7', path: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe' },
        { name: 'Windows PowerShell', path: 'C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe' },
        { name: 'Command Prompt', path: 'C:\\Windows\\System32\\cmd.exe' },
        { name: 'Git Bash', path: 'C:\\Program Files\\Git\\bin\\bash.exe' },
      ])

export const onSettingsChanged = (handler: (settings: Settings) => void): Promise<() => void> =>
  inTauri ? listen<Settings>('settings:changed', (e) => handler(tidySettings(e.payload))) : Promise.resolve(() => {})

export type McpState = 'installed' | 'missing' | 'noCli'

export const STUDIO_MCP_OFF = 'Turn on the MCP server in Roblox Studio first: Assistant › … › Manage MCP Servers › Enable Studio as MCP server'
export type RobloxMcp = { launcher: boolean; claude: McpState; codex: McpState }

let fakeRoblox: RobloxMcp = { launcher: true, claude: 'installed', codex: 'missing' }

export const robloxMcpStatus = (): Promise<RobloxMcp> => (inTauri ? invoke('roblox_mcp_status') : Promise.resolve(fakeRoblox))

export const robloxMcpInstall = (): Promise<RobloxMcp> =>
  inTauri ? invoke('roblox_mcp_install') : Promise.resolve((fakeRoblox = { launcher: true, claude: 'installed', codex: 'installed' }))

export type RuleFile = { path: string; label: string; scope: 'project' | 'global'; readers: ('claude' | 'codex' | 'free')[]; bytes: number | null; mirror: boolean }
export type MirrorState = 'same' | 'written' | 'conflict' | 'off'

const fakeRules: RuleFile[] = [
  { path: 'CLAUDE.md', label: 'CLAUDE.md', scope: 'project', readers: ['claude', 'free'], bytes: 2150, mirror: false },
  { path: 'AGENTS.md', label: 'AGENTS.md', scope: 'project', readers: ['codex'], bytes: 2150, mirror: true },
  { path: '/home/.claude/CLAUDE.md', label: '~/.claude/CLAUDE.md', scope: 'global', readers: ['claude', 'free'], bytes: 18432, mirror: false },
  { path: '/home/.codex/AGENTS.md', label: '~/.codex/AGENTS.md', scope: 'global', readers: ['codex'], bytes: 6144, mirror: false },
]

export const rulesList = (): Promise<RuleFile[]> => (inTauri ? invoke('rules_list', { project: project ?? '' }) : Promise.resolve(fakeRules))

export const rulesMirror = (replace: boolean): Promise<MirrorState> => (inTauri ? invoke('rules_mirror', { project: project ?? '', replace }) : Promise.resolve(replace ? 'written' : 'off'))

export const rulesSync = (): Promise<MirrorState> => (inTauri ? invoke('rules_sync', { project: project ?? '' }) : Promise.resolve('same'))

export const onRulesConflict = (handler: () => void): Promise<() => void> =>
  inTauri ? listenHere('rules:conflict', handler) : Promise.resolve(() => {})

export type Cli = 'claude' | 'codex'
export type McpServer = {
  name: string
  title: string
  plugin: string | null
  kind: 'stdio' | 'http'
  command: string
  envNames: string[]
  clis: Cli[]
  scope: 'user' | 'project' | 'builtin' | 'plugin'
  on: boolean
  roblox: boolean
  locked: boolean
}
export type McpTest = { ok: boolean; text: string }
export type McpEntry = { name: string; kind: 'stdio' | 'http'; command: string; args: string[]; url: string; env: Record<string, string>; clis: Cli[] }
export type McpChange = { file: string; before: string; after: string }

const server = (name: string, command: string, clis: Cli[], extra: Partial<McpServer> = {}): McpServer => ({
  name,
  title: name,
  plugin: null,
  kind: command.startsWith('http') ? 'http' : 'stdio',
  command,
  envNames: [],
  clis,
  scope: 'user',
  on: true,
  roblox: false,
  locked: false,
  ...extra,
})

let fakeMcp: McpServer[] = [
  server('fluw', 'Workspace tools for the agents', ['claude', 'codex'], { scope: 'builtin', locked: true }),
  server('roblox', 'cmd.exe /c cd /d %LOCALAPPDATA%\\Roblox && .\\mcp.bat', ['claude', 'codex'], { roblox: true }),
  ...(sample('mcp') === 'bare'
    ? []
    : [server('blender', 'uvx blender-mcp', ['claude', 'codex']), server('scene-tools', 'node D:\\Tools\\scene-mcp\\server.mjs', ['claude'], { on: false, envNames: ['BLENDER_PORT'] })]),
  server('painter', 'painter --mcp', ['claude']),
  server('meshy', 'https://mcp.meshy.ai/mcp', ['claude', 'codex']),
  server('plugin:figma:figma', 'https://mcp.figma.com/mcp', ['claude'], { title: 'figma', plugin: 'figma', scope: 'plugin', locked: true }),
]

const fakeLine = (e: McpEntry) => (e.kind === 'http' ? e.url : [e.command, ...e.args].join(' '))

export const mcpList = (project: string): Promise<McpServer[]> => (inTauri ? invoke('mcp_list', { project }) : Promise.resolve(fakeMcp))

export const mcpTest = (project: string, name: string): Promise<McpTest> =>
  inTauri
    ? invoke('mcp_test', { project, name })
    : Promise.resolve(name === 'scene-tools' ? { ok: false, text: 'No reply' } : fakeMcp.find((s) => s.name === name)?.kind === 'http' ? { ok: true, text: 'Needs sign-in' } : { ok: true, text: 'Responds' })

export const mcpSetOn = (project: string, name: string, on: boolean): Promise<McpServer[]> =>
  inTauri ? invoke('mcp_set_on', { project, name, on }) : Promise.resolve((fakeMcp = fakeMcp.map((s) => (s.name === name ? { ...s, on } : s))))

const fakeChange = (cli: Cli, e: McpEntry): McpChange => {
  const env = Object.fromEntries(Object.keys(e.env).map((k) => [k, '•••']))
  const added = e.kind === 'http' ? { type: 'http', url: e.url } : { type: 'stdio', command: e.command, args: e.args, env }
  if (cli === 'claude') {
    const before = { painter: { type: 'stdio', command: 'painter', args: ['--mcp'], env: {} } }
    return { file: 'C:\\Users\\you\\.claude.json', before: JSON.stringify({ mcpServers: before }, null, 2), after: JSON.stringify({ mcpServers: { ...before, [e.name]: added } }, null, 2) }
  }
  const before = '[mcp_servers.meshy]\nurl = "https://mcp.meshy.ai/mcp"'
  const body = e.kind === 'http' ? `url = "${e.url}"` : `command = "${e.command}"\nargs = ${JSON.stringify(e.args)}`
  return { file: 'C:\\Users\\you\\.codex\\config.toml', before, after: `${before}\n\n[mcp_servers.${e.name}]\n${body}` }
}

export const mcpPreview = (entry: McpEntry): Promise<McpChange[]> =>
  inTauri ? invoke('mcp_preview', { entry }) : Promise.resolve(entry.clis.map((cli) => fakeChange(cli, entry)))

export const mcpAdd = (project: string, entry: McpEntry): Promise<McpServer[]> =>
  inTauri
    ? invoke('mcp_add', { project, entry })
    : fakeMcp.some((s) => s.name === entry.name)
      ? Promise.reject(`${entry.name} already exists in Claude Code`)
      : Promise.resolve((fakeMcp = [...fakeMcp, server(entry.name, fakeLine(entry), entry.clis, { envNames: Object.keys(entry.env) })]))

export const mcpRemove = (project: string, name: string, cli: Cli): Promise<McpServer[]> =>
  inTauri
    ? invoke('mcp_remove', { project, name, cli })
    : Promise.resolve((fakeMcp = fakeMcp.map((s) => (s.name === name ? { ...s, clis: s.clis.filter((c) => c !== cli) } : s)).filter((s) => s.clis.length)))

export const mcpCopy = (project: string, name: string, to: Cli): Promise<McpServer[]> =>
  inTauri ? invoke('mcp_copy', { project, name, to }) : Promise.resolve((fakeMcp = fakeMcp.map((s) => (s.name === name ? { ...s, clis: [...s.clis, to] } : s))))

const here = project ?? ''
const hour = 60 * 60 * 1000
const lastNight = new Date()
lastNight.setHours(2, 14, 0, 0)

let fakeNight: NightItem[] =
  sample('night') === 'none'
    ? []
    : [
        {
          id: 'n-sample-1',
          project: here,
          chat: 'c-sample-4',
          title: 'Daily rewards streak',
          text: 'Make the daily rewards keep a streak. Missing a day resets it, 7 days in a row gives the chest',
          attachments: [],
          created: Date.now() - hour,
        },
      ]

let fakeReport: NightReport | null =
  sample('night') === 'none'
    ? null
    : {
        started: lastNight.getTime() - 3 * hour,
        ended: lastNight.getTime() + hour,
        results: [
          { project: here, chat: 'c-sample-2', title: 'Shop window prices', outcome: 'done', summary: 'Prices read from the config module; tested in Studio', at: lastNight.getTime() - 2 * hour },
          { project: here, chat: 'c-sample-5', title: 'Why is the pet stuck', outcome: 'ceiling', summary: '', at: lastNight.getTime(), ceiling: 80 },
        ],
      }

export const nightList = (): Promise<NightItem[]> => (inTauri ? invoke('night_list') : Promise.resolve(fakeNight))

export const nightAdd = (chat: string, text: string, attachments: string[]): Promise<NightItem> => {
  if (inTauri) return invoke('night_add', { project: here, chat, text, attachments })
  const item = { id: `n-${Date.now()}`, project: here, chat, title: text.slice(0, 60), text, attachments, created: Date.now() }
  fakeNight = [...fakeNight, item]
  return Promise.resolve(item)
}

export const nightRemove = (id: string): Promise<void> =>
  inTauri ? invoke('night_remove', { id }) : Promise.resolve(void (fakeNight = fakeNight.filter((n) => n.id !== id)))

export const nightSendNow = (id: string): Promise<void> =>
  inTauri ? invoke('night_send_now', { id }) : Promise.resolve(void (fakeNight = fakeNight.filter((n) => n.id !== id)))

export const nightReport = (): Promise<NightReport | null> => (inTauri ? invoke('night_report') : Promise.resolve(fakeReport))

export const nightClear = (): Promise<void> =>
  inTauri ? invoke('night_clear', { project: here }) : Promise.resolve(void (fakeReport = null))

export const onNightChanged = (handler: () => void): Promise<() => void> =>
  inTauri ? listen('night:changed', handler) : Promise.resolve(() => {})

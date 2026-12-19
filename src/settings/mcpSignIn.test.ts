import { beforeEach, describe, expect, it, vi } from 'vitest'

const runInTerminal = vi.hoisted(() => vi.fn())
const accounts = vi.hoisted(() => ({ list: [] as { id: string; provider: 'claude' | 'codex'; label: string }[] }))
const accountMcpLogin = vi.hoisted(() => vi.fn(async (id: string, server: string, title: string) => ({ title: `Sign in to ${title} · ${id}`, line: `login ${id} ${server}` })))
const signedIn = vi.hoisted(() => ({ ids: new Set<string>(), unknown: new Set<string>() }))
const accountMcpSignedIn = vi.hoisted(() =>
  vi.fn(async (id: string, _server: string, _project: string) => (signedIn.unknown.has(id) ? null : signedIn.ids.has(id))),
)
const mcpTest = vi.hoisted(() => vi.fn(async (_project: string, _name: string) => ({ ok: true, text: 'Needs sign-in' })))
const toast = vi.hoisted(() => vi.fn())
vi.mock('../accounts/accounts.svelte', () => ({ runInTerminal, accounts }))
vi.mock('../accounts/ipc', () => ({ accountMcpLogin, accountMcpSignedIn }))
vi.mock('./ipc', () => ({ mcpTest }))
vi.mock('../ui/toast.svelte', () => ({ toast }))
vi.mock('../lib/ipc', async (original) => ({ ...(await original<typeof import('../lib/ipc')>()), project: 'D:/proj' }))

import { list } from '../lib/commands.svelte'
import type { McpServer } from './ipc'
import { signInChoices, signInClis } from './mcp'
import { mcpSignedIn, mcpTests, offerSignIn, signInItems, testMcp } from './mcpSignIn.svelte'

const NEEDS = { ok: true, text: 'Needs sign-in' }
const PRIMARIES = [
  { id: 'claude', provider: 'claude' as const, label: 'Personal' },
  { id: 'codex', provider: 'codex' as const, label: 'Personal' },
]

const row = (name: string, clis: McpServer['clis'], over: Partial<McpServer> = {}): McpServer => ({
  name,
  title: name,
  plugin: null,
  kind: 'http',
  command: 'https://example.test/mcp',
  envNames: [],
  clis,
  scope: 'user',
  on: true,
  roblox: false,
  locked: false,
  ...over,
})

const labels = (items: ReturnType<typeof signInItems>) => items.map((i) => ('label' in i ? i.label : ''))
const run = async (item: ReturnType<typeof signInItems>[number]) => {
  if ('run' in item) item.run()
  await vi.waitFor(() => expect(runInTerminal).toHaveBeenCalled())
}
const palette = () => list().filter((c) => c.id.startsWith('mcp.signIn.')).map((c) => c.label)

describe('mcp sign-in choices', () => {
  it('only offers it on rows that need sign-in', () => {
    const s = row('meshy', ['codex'])
    expect(signInClis(s, NEEDS)).toEqual(['codex'])
    expect(signInClis(s, { ok: true, text: 'Responds' })).toEqual([])
    expect(signInClis(s, { ok: false, text: 'HTTP 401' })).toEqual([])
    expect(signInClis(s, 'testing')).toEqual([])
    expect(signInClis(s, undefined)).toEqual([])
    expect(signInClis({ ...s, scope: 'builtin' }, NEEDS)).toEqual([])
    expect(signInChoices(s, { ok: true, text: 'Responds' }, PRIMARIES)).toEqual([])
  })

  it('gives one choice per account of the server CLIs', () => {
    const extra = [...PRIMARIES, { id: 'a1', provider: 'claude' as const, label: 'Studio' }, { id: 'd4', provider: 'codex' as const, label: 'Work' }]
    expect(signInChoices(row('figma', ['claude']), NEEDS, extra)).toEqual([
      { cli: 'claude', id: 'claude', label: 'Personal' },
      { cli: 'claude', id: 'a1', label: 'Studio' },
    ])
  })

  it('names the CLI when two providers share an account label', () => {
    expect(signInChoices(row('meshy', ['claude', 'codex']), NEEDS, PRIMARIES).map((c) => c.label)).toEqual(['Personal (Claude)', 'Personal (Codex)'])
  })

  it('falls back to the default folder when no accounts are known', () => {
    expect(signInChoices(row('meshy', ['claude', 'codex']), NEEDS, [])).toEqual([
      { cli: 'claude', id: 'claude', label: 'Claude Code' },
      { cli: 'codex', id: 'codex', label: 'Codex' },
    ])
  })
})

describe('mcp sign-in action', () => {
  beforeEach(() => {
    runInTerminal.mockClear()
    accountMcpLogin.mockClear()
    accountMcpSignedIn.mockClear()
    mcpTest.mockClear()
    toast.mockClear()
    signedIn.ids.clear()
    signedIn.unknown.clear()
    accounts.list = PRIMARIES
    for (const key of Object.keys(mcpTests)) delete mcpTests[key]
    for (const key of Object.keys(mcpSignedIn)) delete mcpSignedIn[key]
    offerSignIn([])
  })

  it('asks the account for its login line and opens it in a terminal', async () => {
    const s = row('plugin:figma:figma', ['claude'], { title: 'figma', plugin: 'figma', scope: 'plugin' })
    mcpTests[s.name] = NEEDS
    const items = signInItems(s)
    expect(labels(items)).toEqual(['Sign in with Personal'])
    await run(items[0])
    expect(accountMcpLogin).toHaveBeenCalledWith('claude', 'plugin:figma:figma', 'figma')
    expect(runInTerminal).toHaveBeenCalledWith('Sign in to figma · claude', 'login claude plugin:figma:figma', expect.any(Function))
  })

  it('offers both CLIs when the server is in both', async () => {
    const s = row('meshy', ['claude', 'codex'])
    mcpTests.meshy = NEEDS
    const items = signInItems(s)
    expect(labels(items)).toEqual(['Sign in with Personal (Claude)', 'Sign in with Personal (Codex)'])
    await run(items[1])
    expect(accountMcpLogin).toHaveBeenCalledWith('codex', 'meshy', 'meshy')
  })

  it('lists palette commands only for rows that need sign-in', async () => {
    accounts.list = [...PRIMARIES, { id: 'd4', provider: 'codex', label: 'Work' }]
    mcpTests.meshy = NEEDS
    mcpTests.figma = NEEDS
    mcpTests.painter = { ok: true, text: 'Responds' }
    const servers = [row('meshy', ['codex']), row('figma', ['claude']), row('painter', ['claude'], { kind: 'stdio' }), row('blender', ['codex'])]
    offerSignIn(servers)
    expect(palette()).toEqual(['MCP: Sign in to meshy with Personal', 'MCP: Sign in to meshy with Work', 'MCP: Sign in to figma'])
    mcpTests.meshy = { ok: true, text: 'Responds' }
    offerSignIn(servers)
    expect(palette()).toEqual(['MCP: Sign in to figma'])
    list().find((c) => c.label === 'MCP: Sign in to figma')!.run()
    await vi.waitFor(() => expect(runInTerminal).toHaveBeenCalledWith('Sign in to figma · claude', 'login claude figma', expect.any(Function)))
  })

  it('shows signed in when every account of the server is signed in', async () => {
    accounts.list = [...PRIMARIES, { id: 'a1', provider: 'claude', label: 'Studio' }]
    const s = row('plugin:figma:figma', ['claude'], { title: 'figma', plugin: 'figma', scope: 'plugin' })
    signedIn.ids = new Set(['claude', 'a1'])
    let answer!: () => void
    accountMcpSignedIn.mockImplementationOnce(async (id) => {
      await new Promise<void>((done) => (answer = done))
      return signedIn.ids.has(id)
    })
    const testing = testMcp(s)
    await vi.waitFor(() => expect(accountMcpSignedIn).toHaveBeenCalledTimes(2))
    expect(mcpTests[s.name]).toBe('testing')
    answer()
    await testing
    expect(accountMcpSignedIn.mock.calls.map((c) => c[0]).sort()).toEqual(['a1', 'claude'])
    expect(accountMcpSignedIn).toHaveBeenCalledWith('claude', 'plugin:figma:figma', 'D:/proj')
    expect(mcpTests[s.name]).toEqual({ ok: true, text: 'Signed in' })
    expect(signInItems(s)).toEqual([])
  })

  it('keeps needs sign-in and offers only the accounts not signed in', async () => {
    accounts.list = [...PRIMARIES, { id: 'a1', provider: 'claude', label: 'Studio' }, { id: 'd4', provider: 'codex', label: 'Work' }]
    signedIn.ids = new Set(['claude', 'codex'])
    signedIn.unknown = new Set(['d4'])
    const s = row('meshy', ['claude', 'codex'])
    offerSignIn([s])
    await testMcp(s)
    expect(mcpTests.meshy).toEqual(NEEDS)
    expect(labels(signInItems(s))).toEqual(['Sign in with Studio', 'Sign in with Work'])
    expect(palette()).toEqual(['MCP: Sign in to meshy with Studio', 'MCP: Sign in to meshy with Work'])
  })

  it('leaves other results alone without asking the accounts', async () => {
    mcpTest.mockResolvedValueOnce({ ok: true, text: 'Responds' })
    await testMcp(row('meshy', ['claude']))
    expect(mcpTests.meshy).toEqual({ ok: true, text: 'Responds' })
    expect(accountMcpSignedIn).not.toHaveBeenCalled()
  })

  it('checks the account when the sign-in terminal ends', async () => {
    const s = row('plugin:figma:figma', ['claude'], { title: 'figma', plugin: 'figma', scope: 'plugin' })
    mcpTests[s.name] = NEEDS
    const end = async () => {
      runInTerminal.mockClear()
      const items = signInItems(s)
      await run(items[0])
      ;((runInTerminal.mock.calls[0] as unknown[])[2] as () => void)()
    }
    await end()
    await vi.waitFor(() => expect(toast).toHaveBeenCalledWith('figma still needs sign-in'))
    expect(mcpTest).not.toHaveBeenCalled()

    toast.mockClear()
    signedIn.unknown = new Set(['claude'])
    await end()
    await vi.waitFor(() => expect(accountMcpSignedIn).toHaveBeenCalledTimes(2))
    await new Promise((done) => setTimeout(done, 0))
    expect(toast).not.toHaveBeenCalled()

    signedIn.unknown.clear()
    signedIn.ids = new Set(['claude'])
    await end()
    await vi.waitFor(() => expect(mcpTests[s.name]).toEqual({ ok: true, text: 'Signed in' }))
    expect(toast).toHaveBeenCalledWith('Signed in to figma')
    expect(mcpTest).toHaveBeenCalledWith('D:/proj', 'plugin:figma:figma')
  })
})

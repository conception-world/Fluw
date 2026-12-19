import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { YeetStatus } from './ipc'

const m = vi.hoisted(() => ({
  yeetStatus: vi.fn(),
  yeetStart: vi.fn(),
  yeetStop: vi.fn(),
  yeetSync: vi.fn(),
  yeetPlugin: vi.fn(),
  yeetLog: vi.fn(),
  yeetTakeOver: vi.fn(),
  yeetHasProject: vi.fn(),
  fail: vi.fn(),
  toast: vi.fn(),
}))

vi.mock('./ipc', () => ({
  yeetStatus: m.yeetStatus,
  yeetStart: m.yeetStart,
  yeetStop: m.yeetStop,
  yeetSync: m.yeetSync,
  yeetPlugin: m.yeetPlugin,
  yeetLog: m.yeetLog,
  yeetTakeOver: m.yeetTakeOver,
  yeetHasProject: m.yeetHasProject,
  yeetCreate: vi.fn(),
  yeetPair: vi.fn(),
  onYeetChanged: () => Promise.resolve(() => {}),
  onYeetLog: () => Promise.resolve(() => {}),
  onYeetOpen: () => Promise.resolve(() => {}),
}))
vi.mock('../git/fail', () => ({ fail: m.fail }))
vi.mock('../ui/toast.svelte', () => ({ toast: m.toast }))
vi.mock('../ui/confirm.svelte', () => ({ confirm: vi.fn() }))
vi.mock('../lib/commands.svelte', () => ({ register: () => () => {} }))
vi.mock('../lib/ipc', () => ({ projectOpen: vi.fn() }))
vi.mock('../frame/layout.svelte', () => ({ frame: { layout: {} }, setLayout: vi.fn() }))
vi.mock('../terminal/terminals.svelte', () => ({ openPinned: vi.fn() }))

import { NOT_TAKEN, NO_PLUGIN, REVIEW_IN_STUDIO, chipView, startYeet, syncFrom, takeOver, watchYeet, yeet } from './yeet.svelte'

const status = (over: Partial<YeetStatus>): YeetStatus => ({ phase: { kind: 'stopped' }, connected: false, remember: false, daemonFound: true, ...over })
const flush = () => new Promise((done) => setTimeout(done, 0))

beforeEach(() => {
  vi.clearAllMocks()
  m.yeetSync.mockResolvedValue(undefined)
  m.yeetPlugin.mockResolvedValue(true)
  m.yeetLog.mockResolvedValue([])
  m.yeetStart.mockResolvedValue(status({ phase: { kind: 'starting' } }))
  m.yeetHasProject.mockResolvedValue(true)
  yeet.status = status({})
  yeet.ui = null
})

describe('reopening a project', () => {
  it('starts Yeet by itself when it was remembered and is stopped', async () => {
    m.yeetStatus.mockResolvedValue(status({ remember: true }))
    const stop = watchYeet()
    await flush()
    expect(m.yeetStart).toHaveBeenCalledTimes(1)
    expect(yeet.status.phase.kind).toBe('starting')
    stop()
  })

  it('does not start Yeet when it was not remembered', async () => {
    m.yeetStatus.mockResolvedValue(status({}))
    const stop = watchYeet()
    await flush()
    expect(m.yeetStart).not.toHaveBeenCalled()
    stop()
  })

  it('does not start a second daemon when the window already has one running', async () => {
    m.yeetStatus.mockResolvedValue(status({ remember: true, phase: { kind: 'running', port: 34872 }, connected: true }))
    const stop = watchYeet()
    await flush()
    expect(m.yeetStart).not.toHaveBeenCalled()
    stop()
  })
})

describe('sync buttons', () => {
  it('reports a dropped channel instead of failing silently', async () => {
    m.yeetSync.mockRejectedValue('The channel to the daemon dropped. Reconnecting.')
    await syncFrom('ide')
    expect(m.fail).toHaveBeenCalledTimes(1)
  })

  it('does not send Sync from Studio while the Studio plugin is not connected, and says why', async () => {
    yeet.status = status({ phase: { kind: 'running', port: 34872 }, connected: true })
    m.yeetPlugin.mockResolvedValue(false)
    await syncFrom('studio')
    const told = m.fail.mock.calls.length + m.toast.mock.calls.length
    expect(m.yeetSync).not.toHaveBeenCalled()
    expect(told).toBeGreaterThan(0)
    expect(m.toast).toHaveBeenCalledWith(NO_PLUGIN)
  })

  it('tells the user to confirm in Studio once the sync is sent', async () => {
    yeet.status = status({ phase: { kind: 'running', port: 34872 }, connected: true })
    await syncFrom('studio')
    expect(m.yeetSync).toHaveBeenCalledWith('studio')
    expect(m.toast).toHaveBeenCalledWith(REVIEW_IN_STUDIO)
  })

  it('sends one bulk sync request for a double click on Sync from IDE', async () => {
    yeet.status = status({ phase: { kind: 'running', port: 34872 }, connected: true })
    const pending: (() => void)[] = []
    m.yeetSync.mockImplementation(() => new Promise<void>((done) => pending.push(done)))
    const first = syncFrom('ide')
    const second = syncFrom('ide')
    await vi.waitFor(() => expect(pending.length).toBeGreaterThan(0))
    pending.forEach((done) => done())
    await Promise.all([first, second])
    expect(m.yeetSync).toHaveBeenCalledTimes(1)
    m.yeetSync.mockResolvedValue(undefined)
    await syncFrom('ide')
    expect(m.yeetSync).toHaveBeenCalledTimes(2)
  })
})

describe('status in the title bar', () => {
  const studio = { open: true, place: 4242 }
  const seen = (s: YeetStatus) => chipView(studio, s.phase, s.connected)

  it('shows a reconnecting channel apart from a connected one', () => {
    const up = seen(status({ phase: { kind: 'running', port: 34872 }, connected: true }))
    const down = seen(status({ phase: { kind: 'running', port: 34872 }, connected: false }))
    expect(down).not.toEqual(up)
    expect(down.tone).toBe('busy')
    expect(down.tip).toBe('Yeet connecting on port 34872…')
  })
})

describe('take over from the palette', () => {
  it('says so when no other editor is running Yeet', async () => {
    await takeOver()
    expect(m.yeetTakeOver).not.toHaveBeenCalled()
    expect(m.toast).toHaveBeenCalledWith(NOT_TAKEN)
  })

  it('takes over when another editor runs Yeet', async () => {
    yeet.status = status({ phase: { kind: 'taken', pid: 7, port: 34872 } })
    m.yeetTakeOver.mockResolvedValue(status({ phase: { kind: 'starting' } }))
    await takeOver()
    expect(m.yeetTakeOver).toHaveBeenCalledTimes(1)
    expect(m.toast).not.toHaveBeenCalled()
  })

  it('takes over when a second daemon found the folder locked', async () => {
    yeet.status = status({ phase: { kind: 'locked', pid: 4321 } })
    m.yeetTakeOver.mockResolvedValue(status({ phase: { kind: 'starting' } }))
    await takeOver()
    expect(m.yeetTakeOver).toHaveBeenCalledTimes(1)
    expect(m.toast).not.toHaveBeenCalled()
  })
})

describe('starting Yeet in a folder without a project', () => {
  it('opens the setup guide instead of letting the daemon crash', async () => {
    m.yeetHasProject.mockResolvedValue(false)
    await startYeet()
    expect(m.yeetStart).not.toHaveBeenCalled()
    expect(yeet.ui).toBe('guide')
  })

  it('starts right away when the project file is there', async () => {
    await startYeet()
    expect(m.yeetStart).toHaveBeenCalledTimes(1)
    expect(yeet.ui).toBeNull()
  })
})

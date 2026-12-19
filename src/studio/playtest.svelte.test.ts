import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const m = vi.hoisted(() => ({
  chats: { current: 'a' as string | null, list: [{ id: 'a', status: 'idle' }] as { id: string; status: string }[] },
  dirty: [] as string[],
  saveAll: vi.fn(),
  confirm: vi.fn(),
  yeetStatus: vi.fn(),
  yeetStart: vi.fn(),
  yeetPlugin: vi.fn(),
  studioMark: vi.fn(),
  studioMode: vi.fn(),
  studioOthers: vi.fn(),
  studioOutput: vi.fn(),
  studioPlay: vi.fn(),
  studioSources: vi.fn(),
  fsReadText: vi.fn(),
}))

vi.mock('../chat/state.svelte', () => ({ chats: m.chats }))
vi.mock('../editor/editors.svelte', () => ({ dirtyPaths: () => m.dirty, saveAll: m.saveAll }))
vi.mock('../files/fs', () => ({ fsReadText: m.fsReadText }))
vi.mock('../lib/commands.svelte', () => ({ register: vi.fn() }))
vi.mock('../review/review.svelte', () => ({ review: { changes: null, open: false, busy: false } }))
vi.mock('../ui/confirm.svelte', () => ({ confirm: m.confirm }))
vi.mock('../yeet/ipc', async (original) => ({ ...(await original<typeof import('../yeet/ipc')>()), yeetStatus: m.yeetStatus, yeetStart: m.yeetStart, yeetPlugin: m.yeetPlugin }))
vi.mock('./output.svelte', () => ({ loadIndex: () => Promise.resolve(null) }))
vi.mock('./ipc', () => ({
  studioMark: m.studioMark,
  studioMode: m.studioMode,
  studioOthers: m.studioOthers,
  studioOutput: m.studioOutput,
  studioPlay: m.studioPlay,
  studioSources: m.studioSources,
}))

import { playtest, WAIT } from './playtest.svelte'

const running = { kind: 'running', port: 1 }
let mode: 'edit' | 'play'

beforeEach(() => {
  vi.useFakeTimers()
  mode = 'edit'
  m.chats.current = 'a'
  m.chats.list = [{ id: 'a', status: 'idle' }]
  m.dirty = []
  m.saveAll.mockResolvedValue(true)
  m.confirm.mockResolvedValue(true)
  m.yeetStatus.mockResolvedValue({ phase: running })
  m.yeetStart.mockResolvedValue({ phase: running })
  m.yeetPlugin.mockResolvedValue(true)
  m.studioMark.mockResolvedValue(undefined)
  m.studioMode.mockImplementation(() => Promise.resolve(mode))
  m.studioOthers.mockResolvedValue(0)
  m.studioOutput.mockResolvedValue({ kind: 'ready', place: 1, text: 'before' })
  m.studioPlay.mockImplementation((start: boolean) => {
    mode = start ? 'play' : 'edit'
    return Promise.resolve()
  })
  m.studioSources.mockResolvedValue([])
  m.fsReadText.mockRejectedValue(new Error('none'))
  playtest.run = null
})

afterEach(() => {
  vi.useRealTimers()
  Object.values(m).forEach((v) => typeof v === 'function' && 'mockReset' in v && v.mockReset())
})

describe('playtest steps', () => {
  it('runs the whole test and collects the errors after the nonce', async () => {
    let nonce = ''
    m.studioMark.mockImplementation((n: string) => ((nonce = n), Promise.resolve()))
    m.studioOutput.mockImplementation(() =>
      Promise.resolve({ kind: 'ready', place: 1, text: nonce ? `before\n${nonce}\nboom.x:2: bad\nStack Begin\nScript 'boom.x', Line 2\nStack End` : 'before' }),
    )
    const done = playtest.start(['src/a.luau'])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    expect(playtest.run).toMatchObject({ phase: 'running', playing: true, step: 'Testing in Studio' })
    mode = 'edit'
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await done
    expect(m.studioPlay).toHaveBeenCalledWith(true)
    expect(playtest.run?.phase).toBe('tested')
    expect(playtest.run?.errors.map((e) => e.message)).toEqual(['boom.x:2: bad'])
  })

  it('starts Yeet when it is stopped', async () => {
    let up = false
    m.yeetStatus.mockImplementation(() => Promise.resolve({ phase: up ? running : { kind: 'stopped' }, remember: true }))
    m.yeetStart.mockImplementation(() => ((up = true), Promise.resolve()))
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    expect(m.yeetStart).toHaveBeenCalledTimes(1)
    await playtest.stop()
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    await done
    expect(m.studioPlay).toHaveBeenCalledWith(true)
  })

  it('tests straight through the Studio MCP when the project does not use Yeet', async () => {
    m.yeetStatus.mockResolvedValue({ phase: { kind: 'stopped' }, remember: false })
    const done = playtest.start(['src/a.luau'])
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    await playtest.stop()
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    await done
    expect(m.yeetStart).not.toHaveBeenCalled()
    expect(m.yeetPlugin).not.toHaveBeenCalled()
    expect(m.studioSources).not.toHaveBeenCalled()
    expect(m.studioPlay).toHaveBeenCalledWith(true)
  })

  it('blames the folder lock, not the plugin, when another Yeet holds the project', async () => {
    m.yeetStatus.mockResolvedValue({ phase: { kind: 'locked', pid: 4321 } })
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.yeet + 2000)
    await done
    expect(playtest.run).toMatchObject({ phase: 'failed', error: expect.stringContaining('holding this project folder') })
    expect(m.studioPlay).not.toHaveBeenCalled()
  })

  it('gives up after 30 s when the plugin never connects', async () => {
    m.yeetPlugin.mockResolvedValue(false)
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.plugin + 2000)
    await done
    expect(playtest.run).toMatchObject({ phase: 'failed', error: "The Studio plugin didn't connect. Open the place in Studio with the Yeet plugin on." })
    expect(m.studioPlay).not.toHaveBeenCalled()
  })

  it('stops a running Studio test before starting', async () => {
    mode = 'play'
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(10)
    expect(m.studioPlay.mock.calls[0]).toEqual([false])
    await vi.advanceTimersByTimeAsync(WAIT.play * 2)
    expect(m.studioPlay.mock.calls[1]).toEqual([true])
    mode = 'edit'
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await done
    expect(playtest.run?.phase).toBe('tested')
  })

  it('ends only after two edit reads in a row', async () => {
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    const reads = () => m.studioMode.mock.calls.length
    mode = 'edit'
    await vi.advanceTimersByTimeAsync(WAIT.play)
    expect(playtest.run?.phase).toBe('running')
    mode = 'play'
    await vi.advanceTimersByTimeAsync(WAIT.play)
    mode = 'edit'
    await vi.advanceTimersByTimeAsync(WAIT.play * 2)
    await done
    expect(playtest.run?.phase).toBe('tested')
    expect(reads()).toBeGreaterThan(4)
  })

  it('Stop test stops the Play right away', async () => {
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    expect(playtest.run?.playing).toBe(true)
    await playtest.stop()
    expect(m.studioPlay).toHaveBeenLastCalledWith(false)
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await done
    expect(playtest.run?.phase).toBe('tested')
  })

  it('asks before testing with another chat working, other players or unsaved files', async () => {
    m.chats.list = [{ id: 'a', status: 'idle' }, { id: 'b', status: 'running' }]
    m.dirty = ['x.luau']
    m.studioOthers.mockResolvedValue(2)
    m.confirm.mockResolvedValue(false)
    await playtest.start([])
    expect(m.confirm.mock.calls[0][0].text).toBe('Another chat is still working. Its unfinished changes will be in the test. Test anyway?')
    expect(m.studioPlay).not.toHaveBeenCalled()
    expect(playtest.run).toBeNull()

    m.chats.list = [{ id: 'a', status: 'idle' }]
    await playtest.start([])
    expect(m.confirm.mock.calls[1][0].text).toBe('Save all and test?')
    expect(m.saveAll).not.toHaveBeenCalled()

    m.dirty = []
    await playtest.start([])
    expect(m.confirm.mock.calls[2][0].text).toBe('Other players are in this place. Test anyway?')
    expect(m.studioPlay).not.toHaveBeenCalled()
  })

  it('saves everything after a yes', async () => {
    m.dirty = ['x.luau']
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    expect(m.saveAll).toHaveBeenCalledTimes(1)
    await playtest.stop()
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await done
  })

  it('cancel stops the Play, ends the loop and allows a new start', async () => {
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    expect(playtest.run?.playing).toBe(true)
    playtest.cancel()
    await vi.advanceTimersByTimeAsync(0)
    expect(m.studioPlay).toHaveBeenLastCalledWith(false)
    expect(playtest.run).toBeNull()
    const reads = m.studioMode.mock.calls.length
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    await done
    expect(m.studioMode.mock.calls.length).toBe(reads)
    expect(m.studioPlay.mock.calls.filter((c) => c[0] === false)).toHaveLength(1)
    const again = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    expect(playtest.run).toMatchObject({ phase: 'running', playing: true })
    playtest.cancel()
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await again
  })

  it('keeps failed when Stop cannot stop the Play', async () => {
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    m.studioPlay.mockRejectedValueOnce(new Error('no studio'))
    await playtest.stop()
    await vi.advanceTimersByTimeAsync(WAIT.play * 4)
    await done
    expect(playtest.run).toMatchObject({ phase: 'failed', error: 'no studio' })
  })

  it('Stop test during the start waits for the start, then stops the Play', async () => {
    const order: string[] = []
    let release!: () => void
    m.studioPlay.mockImplementation((start: boolean) => {
      if (start) return new Promise<void>((r) => (release = () => (order.push('start'), r())))
      order.push('stop')
      return Promise.resolve()
    })
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(0)
    expect(playtest.run?.step).toBe('Starting the test')
    expect(playtest.run?.playing).toBe(false)
    const stopped = playtest.stop()
    await vi.advanceTimersByTimeAsync(0)
    expect(order).toEqual([])
    release()
    await stopped
    await done
    expect(order).toEqual(['start', 'stop'])
    expect(playtest.run).toBeNull()
  })

  it('cancel during the start sends the stop after the start', async () => {
    const order: string[] = []
    let release!: () => void
    m.studioPlay.mockImplementation((start: boolean) => {
      if (start) return new Promise<void>((r) => (release = () => (order.push('start'), r())))
      order.push('stop')
      return Promise.resolve()
    })
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(0)
    playtest.cancel()
    release()
    await vi.advanceTimersByTimeAsync(0)
    await done
    expect(order).toEqual(['start', 'stop'])
    expect(playtest.run).toBeNull()
  })

  it('keeps failed when Stop during the start cannot stop the Play', async () => {
    let release!: () => void
    m.studioPlay.mockImplementation((start: boolean) =>
      start ? new Promise<void>((r) => (release = r)) : Promise.reject(new Error('no studio')),
    )
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(0)
    const stopped = playtest.stop()
    release()
    await stopped
    await done
    expect(playtest.run).toMatchObject({ phase: 'failed', error: 'no studio' })
  })

  it('shows the last error when a wait times out', async () => {
    m.yeetPlugin.mockRejectedValue(new Error('Open place 5 in Studio'))
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.plugin + 2000)
    await done
    expect(playtest.run).toMatchObject({ phase: 'failed', error: 'Open place 5 in Studio' })
  })

  it('cancel after a finished test sends no stop', async () => {
    const done = playtest.start([])
    await vi.advanceTimersByTimeAsync(WAIT.play)
    mode = 'edit'
    await vi.advanceTimersByTimeAsync(WAIT.play * 3)
    await done
    expect(playtest.run?.phase).toBe('tested')
    m.studioPlay.mockClear()
    playtest.cancel()
    expect(m.studioPlay).not.toHaveBeenCalled()
  })
})

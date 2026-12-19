import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const ipc = vi.hoisted(() => ({ studioOutput: vi.fn() }))
vi.mock('./ipc', () => ipc)
vi.mock('../files/fs', () => ({ fsReadText: () => Promise.reject(new Error('none')), onFsChanged: () => Promise.resolve(() => {}) }))

import { POLL_MS, RETRY_MS, StudioOut } from './output.svelte'

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  vi.useRealTimers()
  ipc.studioOutput.mockReset()
})

describe('StudioOut polling', () => {
  it('polls every 2 s, never overlaps, and backs off to 10 s after a failure', async () => {
    let release = () => {}
    ipc.studioOutput.mockImplementationOnce(() => new Promise((r) => (release = () => r({ kind: 'ready', place: 1, text: 'a' }))))
    const out = new StudioOut()
    out.watch(true)
    await vi.advanceTimersByTimeAsync(POLL_MS * 3)
    expect(ipc.studioOutput).toHaveBeenCalledTimes(1)

    ipc.studioOutput.mockResolvedValue({ kind: 'failed', message: 'x' })
    release()
    await vi.advanceTimersByTimeAsync(POLL_MS)
    expect(ipc.studioOutput).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(RETRY_MS - 1)
    expect(ipc.studioOutput).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(1)
    expect(ipc.studioOutput).toHaveBeenCalledTimes(3)

    out.watch(false)
    await vi.advanceTimersByTimeAsync(RETRY_MS * 2)
    expect(ipc.studioOutput).toHaveBeenCalledTimes(3)
  })
})

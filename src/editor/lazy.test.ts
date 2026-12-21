import { describe, expect, it, vi } from 'vitest'

const loaded = vi.hoisted(() => ({ count: 0 }))
vi.mock('./monaco', () => {
  loaded.count++
  return { monaco: { name: 'api' }, EDITOR_OPTIONS: {} }
})

describe('loadMonaco', () => {
  it('waits for something to need Monaco, then hands it to everyone who asked, once', async () => {
    const { loadMonaco, onMonaco } = await import('./lazy')
    const early = vi.fn()
    onMonaco(early)
    await Promise.resolve()
    expect(loaded.count).toBe(0)
    expect(early).not.toHaveBeenCalled()

    const api = await loadMonaco()
    expect(early).toHaveBeenCalledWith(api)
    expect(await loadMonaco()).toBe(api)
    expect(loaded.count).toBe(1)

    const late = vi.fn()
    onMonaco(late)
    await loadMonaco()
    expect(late).toHaveBeenCalledWith(api)
    expect(early).toHaveBeenCalledTimes(1)
  })
})

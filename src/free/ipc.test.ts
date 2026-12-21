import { describe, expect, it } from 'vitest'
import { routerUsable, type FreePhase } from './ipc'

const status = (phase: FreePhase, hasKeys: boolean) => ({ phase, version: '1', catalog: 0, hasKeys })

describe('routerUsable', () => {
  it('counts a sleeping router with keys as usable, since it wakes on demand', () => {
    expect(routerUsable(status({ kind: 'stopped' }, true))).toBe(true)
    expect(routerUsable(status({ kind: 'starting' }, true))).toBe(true)
    expect(routerUsable(status({ kind: 'running', requestsToday: 0, fallbacksToday: 0 }, true))).toBe(true)
  })

  it('needs a key and a router that can run', () => {
    expect(routerUsable(status({ kind: 'running', requestsToday: 0, fallbacksToday: 0 }, false))).toBe(false)
    expect(routerUsable(status({ kind: 'noNode' }, true))).toBe(false)
    expect(routerUsable(status({ kind: 'missing' }, true))).toBe(false)
    expect(routerUsable(status({ kind: 'crashed', message: 'x' }, true))).toBe(false)
  })
})

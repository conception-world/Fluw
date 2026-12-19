import { describe, expect, it } from 'vitest'
import { canSendNow, dequeueOnIdle, pauseOnError, nextAfterDelete, ordered, queueOf, removeQueued, shouldQueue } from './state.svelte'

describe('dequeueOnIdle', () => {
  it('running or waiting to idle', () => {
    expect(dequeueOnIdle('running', 'idle')).toBe(true)
    expect(dequeueOnIdle('waiting', 'idle')).toBe(true)
    expect(dequeueOnIdle('running', 'waiting')).toBe(false)
    expect(dequeueOnIdle('running', 'error')).toBe(false)
    expect(dequeueOnIdle('idle', 'idle')).toBe(false)
    expect(dequeueOnIdle('error', 'idle')).toBe(false)
    expect(dequeueOnIdle('idle', 'running')).toBe(false)
  })
})

describe('pauseOnError', () => {
  it('only on entering error', () => {
    expect(pauseOnError('running', 'error')).toBe(true)
    expect(pauseOnError('idle', 'error')).toBe(true)
    expect(pauseOnError('error', 'error')).toBe(false)
    expect(pauseOnError('running', 'idle')).toBe(false)
  })
})

describe('ordered', () => {
  const a = { n: 'a' }
  const b = { n: 'b' }
  const c = { n: 'c' }

  it('applies null seq directly', () => {
    const r = ordered(3, new Map(), { seq: null, line: a })
    expect(r.apply).toEqual([a])
    expect(r.next).toBe(3)
  })

  it('ignores repeated seq', () => {
    const r = ordered(3, new Map(), { seq: 2, line: a })
    expect(r.apply).toEqual([])
    expect(r.next).toBe(3)
  })

  it('applies the expected seq and advances', () => {
    const r = ordered(3, new Map(), { seq: 3, line: a })
    expect(r.apply).toEqual([a])
    expect(r.next).toBe(4)
  })

  it('buffers a gap and flushes in order when it closes', () => {
    const buffer = new Map<number, object>()
    const r1 = ordered(0, buffer, { seq: 2, line: c })
    expect(r1.apply).toEqual([])
    expect(r1.next).toBe(0)
    const r2 = ordered(r1.next, buffer, { seq: 1, line: b })
    expect(r2.apply).toEqual([])
    const r3 = ordered(r2.next, buffer, { seq: 0, line: a })
    expect(r3.apply).toEqual([a, b, c])
    expect(r3.next).toBe(3)
    expect(buffer.size).toBe(0)
  })
})

describe('queues', () => {
  it('are per chat', () => {
    queueOf('a').items.push({ text: 'x', attachments: [] })
    expect(queueOf('b').items).toEqual([])
    expect(queueOf('a')).toBe(queueOf('a'))
    removeQueued('a', 0)
    expect(queueOf('a').items).toEqual([])
  })

  it('canSendNow lets resume send after idle or error, never while busy', () => {
    expect(canSendNow('idle')).toBe(true)
    expect(canSendNow('error')).toBe(true)
    expect(canSendNow('running')).toBe(false)
    expect(canSendNow('waiting')).toBe(false)
    expect(canSendNow(undefined)).toBe(false)
  })

  it('shouldQueue routes busy, paused and non-empty', () => {
    const q = { items: [], paused: false }
    expect(shouldQueue('idle', q)).toBe(false)
    expect(shouldQueue('running', q)).toBe(true)
    expect(shouldQueue('waiting', q)).toBe(true)
    expect(shouldQueue('idle', { items: [], paused: true })).toBe(true)
    expect(shouldQueue('idle', { items: [{ text: 'x', attachments: [] }], paused: false })).toBe(true)
  })
})

describe('nextAfterDelete', () => {
  it('picks the chat that took the slot, else the last, else none', () => {
    expect(nextAfterDelete(['b', 'c'], 0)).toBe('b')
    expect(nextAfterDelete(['a'], 1)).toBe('a')
    expect(nextAfterDelete([], 0)).toBeNull()
  })
})

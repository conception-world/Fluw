import { afterEach, describe, expect, it, vi } from 'vitest'
import { sleeper } from './sleep'

describe('sleeper', () => {
  afterEach(() => vi.useRealTimers())

  it('stops only after the last file has been closed for the whole wait', () => {
    vi.useFakeTimers()
    const stop = vi.fn()
    const count = sleeper(1000, stop)
    count(1)
    vi.advanceTimersByTime(5000)
    expect(stop).not.toHaveBeenCalled()
    count(0)
    vi.advanceTimersByTime(999)
    expect(stop).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(stop).toHaveBeenCalledTimes(1)
  })

  it('a file opened during the wait keeps it running', () => {
    vi.useFakeTimers()
    const stop = vi.fn()
    const count = sleeper(1000, stop)
    count(0)
    vi.advanceTimersByTime(500)
    count(1)
    vi.advanceTimersByTime(5000)
    expect(stop).not.toHaveBeenCalled()
  })
})

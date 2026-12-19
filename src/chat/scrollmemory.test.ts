import { describe, expect, it } from 'vitest'
import { forget, remember, target } from './scrollmemory'

describe('scroll memory', () => {
  it('restores a mid-thread position', () => {
    remember('a', 300, 500, 2000)
    expect(target('a', 2400)).toBe(300)
  })
  it('follows the end when the chat was at the bottom', () => {
    remember('b', 1500, 500, 2000)
    expect(target('b', 2600)).toBe(2600)
  })
  it('ignores a hidden scroller', () => {
    remember('c', 300, 500, 2000)
    remember('c', 0, 0, 0)
    expect(target('c', 2000)).toBe(300)
  })
  it('has nothing for an unknown chat', () => {
    forget('d')
    expect(target('d', 100)).toBeNull()
  })
})

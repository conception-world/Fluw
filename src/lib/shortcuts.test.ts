import { describe, expect, it } from 'vitest'
import { blockReload, preventedElsewhere } from './shortcuts'

const event = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }> = {}) => {
  const e = { key, code: '', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, defaultPrevented: false, ...mods, preventDefault: () => (e.defaultPrevented = true) }
  return e
}

describe('blockReload', () => {
  it('always stops F5 and Ctrl+R, with or without other modifiers', () => {
    for (const e of [event('F5'), event('F5', { shiftKey: true }), event('r', { ctrlKey: true }), event('R', { ctrlKey: true, shiftKey: true }), event('r', { metaKey: true })]) {
      blockReload(e)
      expect(e.defaultPrevented).toBe(true)
    }
  })
  it('still lets a command bound to those keys run', () => {
    const e = event('r', { ctrlKey: true })
    blockReload(e)
    expect(preventedElsewhere(e)).toBe(false)
  })
  it('leaves other keys alone, and other handlers still win', () => {
    const plain = event('r')
    blockReload(plain)
    expect(plain.defaultPrevented).toBe(false)
    const other = event('k', { ctrlKey: true })
    other.preventDefault()
    expect(preventedElsewhere(other)).toBe(true)
  })
})

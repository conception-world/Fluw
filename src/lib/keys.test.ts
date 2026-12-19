import { describe, expect, it } from 'vitest'
import { allowedKeys, isReserved, keyLabel, keyParts, keysFrom, matches, validKeys } from './keys'

const press = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) => ({
  key, code: '', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods,
})

describe('keyLabel', () => {
  it('uses Ctrl and spaces on Windows', () => {
    expect(keyLabel('Mod+Shift+P', false)).toBe('Ctrl Shift P')
  })
  it('uses symbols on Mac', () => {
    expect(keyLabel('Mod+Shift+P', true)).toBe('⌘⇧P')
    expect(keyLabel('Mod+Alt+N', true)).toBe('⌘⌥N')
  })
})

describe('matches', () => {
  it('matches the shifted backtick as a tilde', () => {
    expect(matches(press('~', { ctrlKey: true, shiftKey: true }), 'Mod+Shift+`', false)).toBe(true)
    expect(matches(press('`', { ctrlKey: true }), 'Mod+Shift+`', false)).toBe(false)
  })
  it('matches the Backquote key by code on layouts where the backtick is a dead key', () => {
    expect(matches({ ...press('Dead', { ctrlKey: true, shiftKey: true }), code: 'Backquote' }, 'Mod+Shift+`', false)).toBe(true)
    expect(matches({ ...press('Dead', { ctrlKey: true }), code: 'Backquote' }, 'Mod+Shift+`', false)).toBe(false)
  })
  it('matches Ctrl+B on Windows', () => {
    expect(matches(press('b', { ctrlKey: true }), 'Mod+B', false)).toBe(true)
  })
  it('rejects extra modifiers', () => {
    expect(matches(press('B', { ctrlKey: true, shiftKey: true }), 'Mod+B', false)).toBe(false)
    expect(matches(press('b', { ctrlKey: true, metaKey: true }), 'Mod+B', false)).toBe(false)
  })
  it('uses Cmd on Mac', () => {
    expect(matches(press('b', { metaKey: true }), 'Mod+B', true)).toBe(true)
    expect(matches(press('b', { ctrlKey: true }), 'Mod+B', true)).toBe(false)
  })
  it('matches digits', () => {
    expect(matches(press('3', { ctrlKey: true }), 'Mod+3', false)).toBe(true)
  })
})

describe('recording keys', () => {
  it('builds keys in Mod, Alt, Shift order', () => {
    expect(keysFrom(press('k', { ctrlKey: true, altKey: true, shiftKey: true }), false)).toBe('Mod+Alt+Shift+K')
    expect(keysFrom({ ...press('Dead', { ctrlKey: true, shiftKey: true }), code: 'Backquote' }, false)).toBe('Mod+Shift+`')
    expect(keysFrom(press('F5'), false)).toBe('F5')
    expect(keysFrom(press(' ', { altKey: true }), false)).toBe('Alt+Space')
  })
  it('waits while only modifiers are down and refuses a bare key', () => {
    expect(keysFrom(press('Control', { ctrlKey: true }), false)).toBeNull()
    expect(keysFrom(press('k'), false)).toBeNull()
    expect(keysFrom(press('K', { shiftKey: true }), false)).toBeNull()
  })
  it('matches what it recorded', () => {
    for (const e of [press('k', { ctrlKey: true, altKey: true }), press(' ', { altKey: true }), press('F5')]) expect(matches(e, keysFrom(e, false)!, false)).toBe(true)
  })
})

describe('reserved and valid keys', () => {
  it('reserves copy, paste, cut, undo and select all', () => {
    for (const k of ['Mod+C', 'Mod+V', 'Mod+X', 'Mod+Z', 'Mod+A', 'mod+c']) expect(isReserved(k)).toBe(true)
    expect(isReserved('Mod+Shift+C')).toBe(false)
    expect(allowedKeys('Mod+C')).toBe(false)
    expect(allowedKeys('Mod+Shift+C')).toBe(true)
  })
  it('checks the format', () => {
    for (const k of ['Mod+Shift+`', 'Mod+\\', 'Alt+Shift+F', 'F12']) expect(validKeys(k)).toBe(true)
    for (const k of ['', 'Mod+', 'Mod++', 'Shift+K', 'K', 'F0', 'F25', 'Alt+Mod+K', 'Mod+Mod+K', 'Ctrl+K', 'Mod+Page Down', 7, null]) expect(validKeys(k)).toBe(false)
  })
  it('splits labels into parts', () => {
    expect(keyParts('Mod+Shift+P', false)).toEqual(['Ctrl', 'Shift', 'P'])
  })
})

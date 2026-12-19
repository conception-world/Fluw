import { describe, expect, it } from 'vitest'
import { bindable, bindShortcut, declareElsewhere, bound, conflictWith, effectiveKeys, hintKeys, keysOf, list, pressed, register, run, runKeys, setShortcuts } from './commands.svelte'

describe('commands', () => {
  it('registers, lists and disposes', () => {
    let ran = 0
    const dispose = register({ id: 't.a', label: 'A', run: () => ran++ })
    expect(list().map((c) => c.id)).toContain('t.a')
    run('t.a')
    expect(ran).toBe(1)
    dispose()
    expect(list().map((c) => c.id)).not.toContain('t.a')
  })
  it('hides a command whose when is false', () => {
    let on = false
    const dispose = register({ id: 't.b', label: 'B', run: () => {}, when: () => on })
    expect(list().map((c) => c.id)).not.toContain('t.b')
    on = true
    expect(list().map((c) => c.id)).toContain('t.b')
    dispose()
  })
})

const save = { id: 'file.save', label: 'Save', keys: 'Mod+S' }
const chat = { id: 'view.toggleChat', label: 'Toggle chat', keys: 'Mod+Alt+B' }
const plain = { id: 'view.minimizeChat', label: 'Minimize chat' }

describe('effectiveKeys', () => {
  it('uses the default when the map has no entry', () => {
    expect(effectiveKeys(save, {})).toBe('Mod+S')
  })
  it('uses a rebind and turns off with null', () => {
    expect(effectiveKeys(save, { 'file.save': 'Mod+Alt+K' })).toBe('Mod+Alt+K')
    expect(effectiveKeys(save, { 'file.save': null })).toBeNull()
  })
  it('falls back to the default for an invalid or reserved entry', () => {
    expect(effectiveKeys(save, { 'file.save': 'K' })).toBe('Mod+S')
    expect(effectiveKeys(save, { 'file.save': 'Mod+C' })).toBe('Mod+S')
  })
  it('gives no keys to a command without a default', () => {
    expect(effectiveKeys(plain, { 'view.minimizeChat': 'Mod+Alt+K' })).toBeNull()
  })
})

describe('conflicts', () => {
  it('finds the other command using the keys, ignoring case and itself', () => {
    expect(conflictWith('file.save', 'mod+alt+b', [save, chat], {})).toBe(chat)
    expect(conflictWith('view.toggleChat', 'Mod+Alt+B', [save, chat], {})).toBeNull()
  })
  it('follows rebinds and skips commands that are off', () => {
    expect(conflictWith('view.toggleChat', 'Mod+S', [save, chat], { 'file.save': null })).toBeNull()
    expect(conflictWith('view.toggleChat', 'Mod+Alt+K', [save, chat], { 'file.save': 'Mod+Alt+K' })).toBe(save)
  })
  it('lets two commands keep the default keys they share, and warns once one is rebound onto them', () => {
    const fix = { id: 'studio.askFix', label: 'Ask for a fix', keys: 'Mod+L' }
    const ask = { id: 'editor.askAi', label: 'Ask the AI', keys: 'Mod+L' }
    expect(conflictWith('editor.askAi', 'Mod+L', [fix, ask, save], {})).toBeNull()
    expect(conflictWith('file.save', 'Mod+L', [fix, ask, save], {})).toBe(fix)
    expect(conflictWith('editor.askAi', 'Mod+S', [fix, ask, save], {})).toBe(save)
  })
})

describe('bindShortcut', () => {
  it('stores rebinds and off, and drops the entry when back to the default', () => {
    expect(bindShortcut({}, save, 'Mod+Alt+K')).toEqual({ 'file.save': 'Mod+Alt+K' })
    expect(bindShortcut({}, save, null)).toEqual({ 'file.save': null })
    expect(bindShortcut({ 'file.save': null, x: null }, save, 'mod+s')).toEqual({ x: null })
  })
})

describe('applied map', () => {
  it('drives listening, hints and the bindable list from one place', () => {
    const dispose = register({ id: 't.keys', label: 'Keys', keys: 'Mod+Alt+Q', run: () => {} })
    expect(bindable().map((c) => c.id)).toContain('t.keys')
    expect(bound().some((s) => s.keys === 'Mod+Alt+Q')).toBe(true)
    setShortcuts({ 't.keys': 'Mod+Alt+W' })
    expect(keysOf({ id: 't.keys', keys: 'Mod+Alt+Q' })).toBe('Mod+Alt+W')
    expect(hintKeys('Mod+Alt+Q')).toBe('Mod+Alt+W')
    expect(bound().some((s) => s.keys === 'Mod+Alt+W')).toBe(true)
    setShortcuts({ 't.keys': null })
    expect(hintKeys('Mod+Alt+Q')).toBeUndefined()
    expect(bound().some((s) => s.keys.endsWith('+Q') || s.keys.endsWith('+W'))).toBe(false)
    expect(hintKeys('Enter')).toBe('Enter')
    setShortcuts({})
    dispose()
  })
})

describe('commands bound in another window', () => {
  it('lists declared commands once, after the ones registered here', () => {
    declareElsewhere([{ id: 't.home1', label: 'Home 1', keys: 'Mod+Alt+1' }])
    const ids = () => bindable().map((c) => c.id)
    expect(ids()).toContain('t.home1')
    const dispose = register({ id: 't.home1', label: 'Home 1', keys: 'Mod+Alt+1', run: () => {} })
    expect(ids().filter((id) => id === 't.home1')).toHaveLength(1)
    expect(hintKeys('Mod+Alt+1')).toBe('Mod+Alt+1')
    dispose()
  })
})

const key = (k: string, mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean }> = {}) => ({ key: k, code: `Key${k.toUpperCase()}`, ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, ...mods })

describe('keys the editor handles itself', () => {
  it('runs whatever the map puts on the keys, and nothing when they are off', () => {
    let files = 0
    let other = 0
    const stopFiles = register({ id: 'palette.files', label: 'Go to file', keys: 'Mod+P', run: () => files++ })
    const stopOther = register({ id: 't.other', label: 'Other', keys: 'Mod+Alt+K', run: () => other++ })
    setShortcuts({})
    runKeys('Mod+P')
    expect(files).toBe(1)
    setShortcuts({ 'palette.files': null })
    runKeys('Mod+P')
    expect(files).toBe(1)
    setShortcuts({ 'palette.files': 'Mod+Alt+P', 't.other': 'Mod+P' })
    runKeys('Mod+P')
    expect([files, other]).toEqual([1, 1])
    setShortcuts({})
    stopFiles()
    stopOther()
  })

  it('matches a declared editor key through the map', () => {
    const ask = { id: 'editor.askAi', label: 'Ask the AI', keys: 'Mod+L' }
    declareElsewhere([ask])
    expect(bindable().map((c) => c.id)).toContain('editor.askAi')
    setShortcuts({})
    expect(pressed(key('l'), ask)).toBe(true)
    setShortcuts({ 'editor.askAi': null })
    expect(pressed(key('l'), ask)).toBe(false)
    setShortcuts({ 'editor.askAi': 'Mod+K' })
    expect(pressed(key('l'), ask)).toBe(false)
    expect(pressed(key('k'), ask)).toBe(true)
    setShortcuts({})
  })
})

import { beforeEach, describe, expect, it } from 'vitest'
import { addTerminal, closePinned, closeTerminal, nextName, openPinned, panelEmpty, renameTerminal, resetTerminals, restartTerminal, terms } from './terminals.svelte'

beforeEach(resetTerminals)

describe('terminal tabs', () => {
  it('names new terminals in order and activates the newest', () => {
    addTerminal()
    const second = addTerminal()
    expect(terms.tabs.map((t) => t.name)).toEqual(['Terminal 1', 'Terminal 2'])
    expect(terms.active).toBe(second.id)
  })

  it('reuses the lowest free number after a close', () => {
    const first = addTerminal()
    addTerminal()
    addTerminal()
    closeTerminal(first.id)
    expect(addTerminal().name).toBe('Terminal 1')
    expect(nextName(terms.tabs)).toBe('Terminal 4')
  })

  it('moves focus to a neighbour when the active tab closes', () => {
    const a = addTerminal()
    const b = addTerminal()
    closeTerminal(b.id)
    expect(terms.active).toBe(a.id)
    closeTerminal(a.id)
    expect(terms.active).toBeNull()
  })

  it('keeps a renamed tab out of the numbering', () => {
    const a = addTerminal()
    renameTerminal(a.id, 'Server')
    expect(addTerminal().name).toBe('Terminal 1')
    renameTerminal(a.id, '   ')
    expect(terms.tabs[0].name).toBe('Server')
  })

  it('restart gives the tab a fresh process id', () => {
    const a = addTerminal()
    const before = a.ptyId
    terms.tabs[0].exited = true
    restartTerminal(a.id)
    expect(terms.tabs[0].ptyId).not.toBe(before)
    expect(terms.tabs[0].exited).toBe(false)
  })

  it('builds pty ids that are valid in Tauri event names', () => {
    const a = addTerminal()
    restartTerminal(a.id)
    addTerminal()
    for (const t of terms.tabs) expect(t.ptyId).toMatch(/^[\w:/-]+$/)
  })

  it('keeps the panel non-empty while a pinned tab remains', () => {
    const a = addTerminal()
    openPinned('yeet')
    closeTerminal(a.id)
    expect(panelEmpty()).toBe(false)
    expect(terms.active).toBe('yeet')
    closePinned('yeet')
    expect(panelEmpty()).toBe(true)
    expect(terms.active).toBeNull()
  })

  it('opens a pinned tab once and moves focus to a terminal when it closes', () => {
    const a = addTerminal()
    openPinned('yeet')
    openPinned('yeet')
    expect(terms.pinned).toEqual(['yeet'])
    expect(terms.active).toBe('yeet')
    closePinned('yeet')
    expect(terms.active).toBe(a.id)
  })

  it('pinned tabs only, with no terminal, still count as a non-empty panel', () => {
    openPinned('yeet')
    expect(panelEmpty()).toBe(false)
  })
})

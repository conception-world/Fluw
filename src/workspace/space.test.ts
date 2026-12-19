import { describe, expect, it, vi } from 'vitest'

vi.mock('../frame/layout.svelte', () => ({ showSide: vi.fn() }))

import { canSearchContent, dayLabel, groupHits, highlight, searchVault, space, visibleRows } from './space.svelte'
import type { SpaceItem } from './types'

const item = (path: string, dir = false): SpaceItem => ({ tool: 'vault', path, name: path.slice(path.lastIndexOf('/') + 1), dir, modified: 0 })
const items = [item('Vault/Lore', true), item('Vault/Lore/Old', true), item('Vault/Lore/Old/a.md'), item('Vault/Lore/b.md'), item('Vault/Ideas.md')]
const shown = (open: Record<string, boolean>, q = '') => visibleRows(items, open, q).map((r) => `${r.depth}:${r.item.name}`)

describe('vault rows', () => {
  it('show children only under open folders', () => {
    expect(shown({})).toEqual(['0:Lore', '0:Ideas.md'])
    expect(shown({ 'Vault/Lore': true })).toEqual(['0:Lore', '1:Old', '1:b.md', '0:Ideas.md'])
    expect(shown({ 'Vault/Lore/Old': true })).toEqual(['0:Lore', '0:Ideas.md'])
    expect(shown({ 'Vault/Lore': true, 'Vault/Lore/Old': true })).toEqual(['0:Lore', '1:Old', '2:a.md', '1:b.md', '0:Ideas.md'])
  })
  it('search lists matching files flat', () => {
    expect(shown({}, 'IDE')).toEqual(['0:Ideas.md'])
    expect(shown({}, 'lore')).toEqual([])
  })
  it('labels days', () => {
    const now = new Date(2026, 11, 17, 15)
    expect(dayLabel(new Date(2026, 11, 17, 1).getTime(), now)).toBe('today')
    expect(dayLabel(new Date(2026, 11, 14).getTime(), now)).toBe('Dec 14')
  })
})

describe('vault search', () => {
  const hit = (path: string, line: number) => ({ path, line, text: `${path}:${line}` })

  it('groups content hits by note, name matches first', () => {
    const hits = [hit('Vault/Economy.md', 3), hit('Vault/Lore/Shrine.md', 1), hit('Vault/Economy.md', 9), hit('Vault/Rebirth.md', 2)]
    expect(groupHits(['Vault/Rebirth.md', 'Vault/Ideas.md'], hits)).toEqual([
      { path: 'Vault/Rebirth.md', hits: [hit('Vault/Rebirth.md', 2)] },
      { path: 'Vault/Ideas.md', hits: [] },
      { path: 'Vault/Economy.md', hits: [hit('Vault/Economy.md', 3), hit('Vault/Economy.md', 9)] },
      { path: 'Vault/Lore/Shrine.md', hits: [hit('Vault/Lore/Shrine.md', 1)] },
    ])
  })

  it('marks every match of the term, ignoring case', () => {
    expect(highlight('Each Rebirth after a rebirth', 'rebirth')).toEqual([
      { text: 'Each ', on: false },
      { text: 'Rebirth', on: true },
      { text: ' after a ', on: false },
      { text: 'rebirth', on: true },
    ])
    expect(highlight('plain', ' ')).toEqual([{ text: 'plain', on: false }])
  })
})

describe('vault guard', () => {
  const info = (vault: boolean) => ({ root: 'D:/p/Workspace', tools: { vault, notes: true, kanban: true, canvas: true } }) as never

  it('skips content search without a vault or with a short query', () => {
    space.info = info(false)
    expect(canSearchContent('lore')).toBe(false)
    space.info = info(true)
    expect(canSearchContent('lore')).toBe(true)
    expect(canSearchContent(' a ')).toBe(false)
  })
  it('does nothing on a tag click without a vault', () => {
    space.info = info(false)
    space.searchAsk = null
    searchVault('#tag')
    expect(space.searchAsk).toBeNull()
    space.info = info(true)
    searchVault('#tag')
    expect(space.searchAsk).toBe('#tag')
  })
})

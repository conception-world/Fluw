import { beforeEach, describe, expect, it, vi } from 'vitest'

const listing: Record<string, { name: string; path: string; dir: boolean }[]> = {}

vi.mock('./fs', () => ({
  fsListDir: vi.fn((dir: string) => Promise.resolve(listing[dir] ?? [])),
  fsRename: vi.fn(() => Promise.resolve()),
  fsCreateFile: vi.fn(),
  fsCreateDir: vi.fn(),
  fsTrash: vi.fn(),
}))

import { loadDir, relocate, resetTree, rows, toggle, tree } from './tree.svelte'

const dir = (path: string) => ({ name: path.split('/').pop()!, path, dir: true })
const file = (path: string) => ({ name: path.split('/').pop()!, path, dir: false })

describe('relocate', () => {
  beforeEach(async () => {
    for (const k of Object.keys(listing)) delete listing[k]
    listing[''] = [dir('src')]
    listing['src'] = [dir('src/ui'), file('src/a.luau')]
    listing['src/ui'] = [file('src/ui/hud.luau')]
    await resetTree()
    await toggle('src')
    await toggle('src/ui')
  })

  it('renames an expanded folder and rebuilds its children under the new path', async () => {
    listing[''] = [dir('lib')]
    listing['lib'] = [dir('lib/ui'), file('lib/a.luau')]
    listing['lib/ui'] = [file('lib/ui/hud.luau')]
    await relocate('src', 'lib')
    expect(tree.entries['src']).toBeUndefined()
    expect(tree.open['lib']).toBe(true)
    expect(tree.open['lib/ui']).toBe(true)
    expect(rows().map((r) => r.entry.path)).toEqual(['lib', 'lib/ui', 'lib/ui/hud.luau', 'lib/a.luau'])
  })

  it('reloads a cached folder when it is opened again', async () => {
    await toggle('src')
    listing['src'] = [file('src/new.luau')]
    await toggle('src')
    expect(rows().map((r) => r.entry.path)).toEqual(['src', 'src/new.luau'])
  })

  it('keeps the newest listing when loads finish out of order', async () => {
    const { fsListDir } = await import('./fs')
    let release: (v: never[]) => void = () => {}
    vi.mocked(fsListDir).mockImplementationOnce(() => new Promise((r) => (release = r as never)))
    const slow = loadDir('src')
    listing['src'] = [file('src/fresh.luau')]
    await loadDir('src')
    release([])
    await slow
    expect(tree.entries['src'].map((e) => e.path)).toEqual(['src/fresh.luau'])
  })
})
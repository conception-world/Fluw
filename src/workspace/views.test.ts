import { describe, expect, it, vi } from 'vitest'

vi.mock('../lib/ipc', () => ({ inTauri: false, project: 'D:/Games/Obby', sample: () => null }))

describe('open workspace views', () => {
  it('flush and report unsaved edits for the item and everything under it', async () => {
    const { flushUnder, openView, viewDirtyUnder } = await import('./views')
    const order: string[] = []
    let dirty = true
    const close = openView('D:/Games/Obby/Workspace/Vault/Lore/a.md', {
      kind: 'note',
      dirty: () => dirty,
      flush: async () => {
        order.push('flush')
        dirty = false
      },
    })
    openView('D:/Games/Obby/Workspace/Kanban/b.md', { kind: 'note', dirty: () => true, flush: async () => order.push('other') })
    expect(viewDirtyUnder('Workspace/Vault/Lore/a.md')).toBe(true)
    expect(viewDirtyUnder('Workspace/Vault')).toBe(true)
    expect(viewDirtyUnder('Workspace/Vault/Lo')).toBe(false)
    await flushUnder('Workspace/Vault/Lore')
    expect(order).toEqual(['flush'])
    expect(viewDirtyUnder('Workspace/Vault')).toBe(false)
    dirty = true
    close()
    expect(viewDirtyUnder('Workspace/Vault')).toBe(false)
  })
})

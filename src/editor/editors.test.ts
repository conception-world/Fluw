import { describe, expect, it, vi } from 'vitest'

vi.mock('./monaco', () => {
  const createModel = (text: string) => {
    let value = text
    return { getValue: () => value, setValue: (v: string) => (value = v), getFullModelRange: () => ({}), pushEditOperations: (_s: unknown, ops: { text: string }[]) => (value = ops[0].text), onDidChangeContent: () => ({}), dispose: () => {} }
  }
  return { monaco: { editor: { createModel }, Uri: { file: (p: string) => p } } }
})
vi.mock('../files/fs', () => ({ fsReadText: vi.fn((p: string) => Promise.resolve(`text of ${p}`)), fsWriteText: vi.fn(), onFsChanged: vi.fn(), absolutePath: (p: string) => p }))
vi.mock('../ui/confirm.svelte', () => ({ choose: vi.fn() }))
vi.mock('../ui/toast.svelte', () => ({ toast: vi.fn() }))
vi.mock('../lib/ipc', () => ({ inTauri: true, project: 'D:\\Games\\Obby' }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async (cmd: string) => (cmd === 'fs_save_as' ? 'C:/Copies/c.md' : undefined)) }))

import { diskAction, dirtyPaths, isNotFound, onDiskChanged, saveConflicts, editors, hasDirtyUnder, openFile, renamePath, openPreview, removePath, closeOthers, closeAllEditors, restoreEditors, splitActive, requestClose, confirmWindowClose } from './editors.svelte'
import { openView } from '../workspace/views'
import { keep, kept, take } from '../workspace/unsaved.svelte'
import { invoke } from '@tauri-apps/api/core'
import { access } from '../lib/access.svelte'
import { activePath, pathsOf } from './groups'
import { choose } from '../ui/confirm.svelte'

describe('renamePath', () => {
  it('moves tabs, docs and the active tab under a renamed folder', async () => {
    await openFile('src/a.luau')
    await openFile('src/ui/hud.luau', 3)
    await openFile('other.md')
    await openFile('src/ui/hud.luau')
    renamePath('src', 'lib')
    expect(editors.groups[0].tabs).toEqual(['lib/a.luau', 'lib/ui/hud.luau', 'other.md'])
    expect(activePath(editors)).toBe('lib/ui/hud.luau')
    expect(editors.docs['lib/a.luau'].saved).toBe('text of src/a.luau')
    expect(editors.docs['src/a.luau']).toBeUndefined()
    expect(editors.reveal).toBeNull()
  })

  it('reports dirty tabs under a path', async () => {
    editors.docs['lib/a.luau'].text = 'changed'
    expect(hasDirtyUnder('lib')).toBe(true)
    expect(hasDirtyUnder('other.md')).toBe(false)
  })
})

describe('diskAction', () => {
  const base = { dirty: false, buffer: 'a', saved: 'a', disk: 'a' as string | null }
  it('ignores a disk equal to the saved text', () => expect(diskAction(base)).toBe('ignore'))
  it('reloads a clean tab', () => expect(diskAction({ ...base, disk: 'b' })).toBe('reload'))
  it('asks on a dirty tab', () => expect(diskAction({ ...base, dirty: true, buffer: 'c', disk: 'b' })).toBe('ask'))
  it('adopts a disk equal to the buffer', () => expect(diskAction({ ...base, dirty: true, buffer: 'b', disk: 'b' })).toBe('adopt'))
  it('flags a deleted file', () => expect(diskAction({ ...base, disk: null })).toBe('deleted'))
})

describe('dirtyPaths', () => {
  it('lists dirty tabs only', async () => {
    await openFile('dirty.md')
    await openFile('clean.md')
    editors.docs['dirty.md'].text = 'changed'
    expect(dirtyPaths()).toContain('dirty.md')
    expect(dirtyPaths()).not.toContain('clean.md')
  })
})

describe('saveConflicts', () => {
  it('conflicts when disk differs from both saved and the text to write', () => expect(saveConflicts({ saved: 'a', text: 'b', disk: 'c' })).toBe(true))
  it('does not when disk is unchanged', () => expect(saveConflicts({ saved: 'a', text: 'b', disk: 'a' })).toBe(false))
  it('does not when disk already equals the text', () => expect(saveConflicts({ saved: 'a', text: 'b', disk: 'b' })).toBe(false))
  it('does not when the file is gone', () => expect(saveConflicts({ saved: 'a', text: 'b', disk: null })).toBe(false))
})

describe('isNotFound', () => {
  it('recognizes missing files only', () => {
    expect(isNotFound('The system cannot find the file specified. (os error 2)')).toBe(true)
    expect(isNotFound('Access is denied. (os error 5)')).toBe(false)
  })
})

describe('onDiskChanged ordering', () => {
  it('applies reads for one path in order', async () => {
    const { fsReadText } = await import('../files/fs')
    await openFile('order.md')
    const read = vi.mocked(fsReadText)
    let release!: () => void
    read.mockImplementationOnce(() => new Promise((r) => (release = () => r('old'))))
    read.mockImplementationOnce(() => Promise.resolve('new'))
    const first = onDiskChanged(['order.md'])
    const second = onDiskChanged(['order.md'])
    await Promise.resolve()
    release()
    await Promise.all([first, second])
    expect(editors.docs['order.md'].saved).toBe('new')
  })
})

const reset = async () => {
  await closeAllEditors()
}

const cancelSaveAs = () => {
  const base = vi.mocked(invoke).getMockImplementation()!
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd !== 'fs_save_as') return base(cmd, args)
    vi.mocked(invoke).mockImplementation(base)
    return null
  })
}

describe('closing many', () => {
  it('closes others in a group without asking when clean', async () => {
    await reset()
    for (const p of ['x.md', 'y.md', 'z.md']) await openFile(p)
    await closeOthers(editors.groups[0].id, 'y.md')
    expect(editors.groups[0].tabs).toEqual(['y.md'])
    expect(editors.docs['x.md']).toBeUndefined()
  })

  it('asks once for several dirty files and cancels cleanly', async () => {
    await reset()
    for (const p of ['d1.md', 'd2.md', 'keep.md']) await openFile(p)
    editors.docs['d1.md'].text = 'm'
    editors.docs['d2.md'].text = 'm'
    vi.mocked(choose).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('cancel')
    await closeOthers(editors.groups[0].id, 'keep.md')
    expect(choose).toHaveBeenCalledTimes(1)
    expect(vi.mocked(choose).mock.calls[0][0].text).toBe('You have unsaved changes in 2 files')
    expect(pathsOf(editors)).toHaveLength(3)
    vi.mocked(choose).mockResolvedValueOnce('alt')
    await closeAllEditors()
    expect(editors.groups).toEqual([])
    expect(editors.docs['d1.md']).toBeUndefined()
  })

  it('writes the open workspace views before asking about unsaved files', async () => {
    await reset()
    await openFile('w.md')
    editors.docs['w.md'].text = 'm'
    const order: string[] = []
    const close = openView('D:/Games/Obby/Workspace/Notes/a.md', { kind: 'note', dirty: () => true, flush: async () => void order.push('flush') })
    vi.mocked(choose).mockImplementationOnce(async () => (order.push('ask'), 'cancel'))
    expect(await confirmWindowClose()).toBe(false)
    expect(order).toEqual(['flush', 'ask'])
    close()
  })

  it('asks about a workspace view that is still unsaved after its flush', async () => {
    await reset()
    const close = openView('D:/Games/Obby/Workspace/Notes/b.md', { kind: 'note', dirty: () => true, flush: async () => {} })
    vi.mocked(choose).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('cancel')
    expect(await confirmWindowClose()).toBe(false)
    expect(vi.mocked(choose).mock.calls[0][0].text).toBe('You have unsaved changes in 1 file')
    vi.mocked(choose).mockResolvedValueOnce('alt')
    expect(await confirmWindowClose()).toBe(true)
    vi.mocked(choose).mockResolvedValueOnce('ok')
    expect(await confirmWindowClose()).toBe(false)
    close()
  })

  it('counts text kept from an unmounted view and offers Save as when read-only', async () => {
    await reset()
    keep('D:/Games/Obby/Workspace/Notes/c.md', 'note', 'typed')
    access.readOnly = true
    vi.mocked(choose).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('cancel')
    expect(await confirmWindowClose()).toBe(false)
    const call = vi.mocked(choose).mock.calls[0][0]
    expect(call.text).toMatch(/^You have unsaved changes in 1 file\./)
    expect(call.ok).toBe('Save as…')
    vi.mocked(choose).mockResolvedValueOnce('alt')
    expect(await confirmWindowClose()).toBe(true)
    expect(take('D:/Games/Obby/Workspace/Notes/c.md')?.text).toBe('typed')
    access.readOnly = false
  })

  it('offers Save as for every unsaved tab when closing many in a read-only folder', async () => {
    await reset()
    for (const p of ['ro1.md', 'ro2.md']) await openFile(p)
    editors.docs['ro1.md'].text = 'm'
    const raw = 'D:/Games/Obby/Workspace/Notes/g.md'
    await openFile(`note:${raw}`)
    keep(raw, 'note', 'typed', 'disk')
    access.readOnly = true
    vi.mocked(invoke).mockClear()
    vi.mocked(choose).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    await closeOthers(editors.groups[0].id, 'ro2.md')
    const call = vi.mocked(choose).mock.calls[0][0]
    expect(call.ok).toBe('Save as…')
    expect(call.text).toMatch(/^You have unsaved changes in 2 files\./)
    expect(vi.mocked(invoke).mock.calls.filter((c) => c[0] === 'fs_save_as').map((c) => (c[1] as { text: string }).text)).toEqual(['m', 'typed'])
    expect(kept(raw)).toBeNull()
    expect(pathsOf(editors)).toEqual(['ro2.md'])
    access.readOnly = false
  })

  it('keeps every tab open when Save as is cancelled while closing many', async () => {
    await reset()
    for (const p of ['ro3.md', 'ro4.md']) await openFile(p)
    editors.docs['ro3.md'].text = 'm'
    access.readOnly = true
    cancelSaveAs()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    await closeAllEditors()
    expect(pathsOf(editors)).toEqual(['ro3.md', 'ro4.md'])
    expect(editors.docs['ro3.md'].text).toBe('m')
    access.readOnly = false
  })

  it('offers Save as for a changed file closed in a read-only folder', async () => {
    await reset()
    await openFile('ro5.md')
    editors.docs['ro5.md'].text = 'm'
    access.readOnly = true
    vi.mocked(invoke).mockClear()
    vi.mocked(choose).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    await requestClose('ro5.md')
    expect(vi.mocked(choose).mock.calls[0][0].ok).toBe('Save as…')
    expect(vi.mocked(invoke).mock.calls).toContainEqual(['fs_save_as', expect.objectContaining({ text: 'm' })])
    expect(pathsOf(editors)).not.toContain('ro5.md')
    access.readOnly = false
  })

  it('falls back to Save as on close in a writable folder and drops what it saved', async () => {
    await reset()
    keep('D:/Games/Obby/Workspace/Notes/d.md', 'note', 'typed', 'disk')
    vi.mocked(invoke).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    expect(await confirmWindowClose()).toBe(true)
    expect(vi.mocked(invoke).mock.calls).toContainEqual(['fs_save_as', expect.objectContaining({ text: 'typed' })])
    expect(kept('D:/Games/Obby/Workspace/Notes/d.md')).toBeNull()
  })

  it('saves the stored text, not the open view, when a view tab closes with Save as', async () => {
    await reset()
    const raw = 'D:/Games/Obby/Workspace/Notes/e.md'
    await openFile(`note:${raw}`)
    keep(raw, 'note', 'typed', 'disk')
    const close = openView(raw, { kind: 'note', dirty: () => false, flush: async () => {}, text: () => 'disk' })
    vi.mocked(invoke).mockClear()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    await requestClose(`note:${raw}`)
    expect(vi.mocked(invoke).mock.calls).toContainEqual(['fs_save_as', expect.objectContaining({ text: 'typed' })])
    expect(kept(raw)).toBeNull()
    expect(pathsOf(editors)).not.toContain(`note:${raw}`)
    close()
  })

  it('keeps a stored copy when Save as is cancelled on tab close', async () => {
    await reset()
    const raw = 'D:/Games/Obby/Workspace/Notes/f.md'
    await openFile(`note:${raw}`)
    keep(raw, 'note', 'typed', 'disk')
    cancelSaveAs()
    vi.mocked(choose).mockResolvedValueOnce('ok')
    await requestClose(`note:${raw}`)
    expect(kept(raw)?.text).toBe('typed')
    expect(pathsOf(editors)).toContain(`note:${raw}`)
    take(raw)
  })

  it('warns before trash when the only unsaved text is stored', async () => {
    await reset()
    keep('D:/Games/Obby/Workspace/Notes/g.md', 'note', 'typed', 'disk')
    expect(hasDirtyUnder('Workspace/Notes')).toBe(true)
    expect(hasDirtyUnder('Workspace/Kanban')).toBe(false)
    renamePath('Workspace/Notes', 'Workspace/Ideas')
    expect(kept('D:/Games/Obby/Workspace/Ideas/g.md')?.text).toBe('typed')
    expect(hasDirtyUnder('Workspace/Notes')).toBe(false)
    take('D:/Games/Obby/Workspace/Ideas/g.md')
  })

  it('keeps the model while another group shows the path', async () => {
    await reset()
    await openFile('s.md')
    splitActive()
    expect(editors.groups).toHaveLength(2)
    await requestClose('s.md', editors.groups[0].id)
    expect(editors.groups).toHaveLength(1)
    expect(editors.docs['s.md']).toBeDefined()
  })
})

describe('restoreEditors', () => {
  it('skips files that no longer exist', async () => {
    await reset()
    const { fsReadText } = await import('../files/fs')
    vi.mocked(fsReadText).mockImplementation((p: string) => (p === 'gone.md' ? Promise.reject(new Error('os error 2')) : Promise.resolve(`text of ${p}`)))
    await restoreEditors({ groups: [{ tabs: ['r1.md', 'gone.md'], active: 'gone.md' }, { tabs: ['gone.md'], active: null }, { tabs: ['r2.md'], active: 'r2.md' }], activeGroup: 2, widths: [0.5, 0.2, 0.3] })
    expect(editors.groups.map((g) => g.tabs)).toEqual([['r1.md'], ['r2.md']])
    expect(editors.docs['r1.md']).toBeDefined()
    expect(editors.docs['gone.md']).toBeUndefined()
  })
})

describe('preview tabs', () => {
  it('follow renames, are never dirty and close with their file', async () => {
    await reset()
    await openFile('docs/a.md')
    openPreview('docs/a.md')
    expect(pathsOf(editors)).toEqual(['docs/a.md', 'preview:docs/a.md'])
    expect(dirtyPaths()).toEqual([])
    renamePath('docs', 'doc')
    expect(pathsOf(editors)).toEqual(['doc/a.md', 'preview:doc/a.md'])
    removePath('doc/a.md')
    expect(pathsOf(editors)).toEqual([])
  })
})

describe('workspace tabs', () => {
  it('open by folder, follow renames, restore and close with their file', async () => {
    await reset()
    await openFile('Workspace/Notes/Shop.md')
    await openFile('Workspace/Kanban/Update 3.md')
    await openFile('Workspace/Notes/Shop.md', 4)
    expect(pathsOf(editors)).toEqual(['note:D:/Games/Obby/Workspace/Notes/Shop.md', 'board:D:/Games/Obby/Workspace/Kanban/Update 3.md', 'Workspace/Notes/Shop.md'])
    renamePath('Workspace/Notes/Shop.md', 'Workspace/Notes/Shop UI.md')
    expect(pathsOf(editors)[0]).toBe('note:D:/Games/Obby/Workspace/Notes/Shop UI.md')
    removePath('Workspace/Kanban')
    expect(pathsOf(editors)).toEqual(['note:D:/Games/Obby/Workspace/Notes/Shop UI.md', 'Workspace/Notes/Shop UI.md'])
  })
})

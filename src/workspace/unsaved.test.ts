import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../lib/ipc', () => ({ inTauri: false, project: 'D:/Games/Obby' }))

import { access } from '../lib/access.svelte'
import { arrive, forget, keep, kept, keptEntries, leave, restoreStep, skipLeave, take, type Kept } from './unsaved.svelte'

const PATH = 'D:/Games/Obby/Workspace/Notes/a.md'

const view = (o: { dirty?: boolean; saves?: 'ok' | 'fail' } = {}) => {
  let dirty = o.dirty ?? true
  const attempt = vi.fn(async () => {
    if (o.saves === 'ok') dirty = false
    if (o.saves === 'fail') throw new Error('disk full')
  })
  return { dirty: () => dirty, text: 'typed', base: 'disk', attempt }
}

beforeEach(() => {
  for (const [path] of keptEntries()) forget(path)
  access.readOnly = false
})

describe('leave', () => {
  it('keeps the text of a dirty view without writing when read-only', async () => {
    access.readOnly = true
    const v = view()
    await leave(PATH, 'note', v)
    expect(v.attempt).not.toHaveBeenCalled()
    expect(kept(PATH)).toEqual({ kind: 'note', text: 'typed', base: 'disk' })
  })

  it('keeps the text when the save fails or the view stays dirty', async () => {
    const failing = view({ saves: 'fail' })
    await leave(PATH, 'note', failing)
    expect(failing.attempt).toHaveBeenCalledOnce()
    expect(kept(PATH)?.text).toBe('typed')
    forget(PATH)
    await leave(PATH, 'canvas', view())
    expect(kept(PATH)?.kind).toBe('canvas')
  })

  it('keeps nothing after a successful save or for a clean view', async () => {
    await leave(PATH, 'note', view({ saves: 'ok' }))
    expect(kept(PATH)).toBeNull()
    const clean = view({ dirty: false })
    await leave(PATH, 'note', clean)
    expect(clean.attempt).not.toHaveBeenCalled()
    expect(kept(PATH)).toBeNull()
  })

  it('stores the text before the save attempt finishes', async () => {
    let finish = () => {}
    const v = { dirty: () => true, text: 'typed', base: 'disk', attempt: () => new Promise<void>((r) => (finish = r)) }
    const done = leave(PATH, 'note', v)
    expect(kept(PATH)?.text).toBe('typed')
    finish()
    await done
  })

  it('drops the text once after a discard, and only for that leave', async () => {
    keep(PATH, 'note', 'old', 'disk')
    forget(PATH)
    skipLeave(PATH)
    const v = view()
    await leave(PATH, 'note', v)
    expect(v.attempt).not.toHaveBeenCalled()
    expect(kept(PATH)).toBeNull()
    await leave(PATH, 'note', view())
    expect(kept(PATH)?.text).toBe('typed')
  })

  it('clears a discard on the next mount so a later leave still keeps the text', async () => {
    skipLeave(PATH)
    arrive(PATH, { clean: () => false, adopt: () => {} })()
    await leave(PATH, 'note', view())
    expect(kept(PATH)?.text).toBe('typed')
  })

  it('hands the text to a clean view of the same file that is still open', async () => {
    access.readOnly = true
    const got: Kept[] = []
    const off = arrive(PATH, { clean: () => true, adopt: (k) => got.push(k) })
    await leave(PATH, 'board', view())
    expect(got).toEqual([{ kind: 'board', text: 'typed', base: 'disk' }])
    expect(kept(PATH)).toBeNull()
    off()
  })

  it('leaves the text stored when the other open view has its own changes', async () => {
    access.readOnly = true
    const adopt = vi.fn()
    const off = arrive(PATH, { clean: () => false, adopt })
    await leave(PATH, 'note', view())
    expect(adopt).not.toHaveBeenCalled()
    expect(kept(PATH)?.text).toBe('typed')
    off()
  })
})

describe('restore', () => {
  it('takes the stored text on mount', () => {
    keep(PATH, 'note', 'typed', 'disk')
    const adopt = vi.fn()
    arrive(PATH, { clean: () => true, adopt })()
    expect(adopt).toHaveBeenCalledWith(expect.objectContaining({ text: 'typed', base: 'disk' }))
    expect(take(PATH)).toBeNull()
  })

  it('reports a conflict when the disk changed since the text was stored', () => {
    const k: Kept = { kind: 'note', text: 'typed', base: 'disk' }
    expect(restoreStep(k, 'disk')).toBe('restore')
    expect(restoreStep(k, 'typed')).toBe('clean')
    expect(restoreStep(k, 'agent edit')).toBe('conflict')
    const same = (a: string, b: string) => JSON.stringify(JSON.parse(a)) === JSON.stringify(JSON.parse(b))
    expect(restoreStep({ kind: 'canvas', text: '{"n":2}', base: '{"n":1}' }, '{ "n": 1 }', same)).toBe('restore')
    expect(restoreStep({ kind: 'canvas', text: '{"n":2}', base: '{"n":1}' }, '{"n":3}', same)).toBe('conflict')
  })
})

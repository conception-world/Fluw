import { describe, expect, it, vi } from 'vitest'

vi.mock('../lib/ipc', () => ({ layoutGet: vi.fn(), layoutSet: vi.fn(async () => {}), project: null }))
vi.mock('../ui/toast.svelte', () => ({ toast: vi.fn() }))

import { frame, showSide } from './layout.svelte'
import { DEFAULT_LAYOUT, effectiveLayout } from '../lib/layout'

describe('showSide', () => {
  it('opens the overlay only when the sidebar is an overlay', () => {
    frame.overlay = false
    frame.effective = effectiveLayout(DEFAULT_LAYOUT, { width: 1280, height: 800 }, 'chat')
    showSide('git')
    expect(frame.layout).toMatchObject({ side: true, view: 'git' })
    expect(frame.overlay).toBe(false)
    frame.effective = effectiveLayout(DEFAULT_LAYOUT, { width: 900, height: 800 }, 'chat')
    showSide('work')
    expect(frame.layout.view).toBe('work')
    expect(frame.overlay).toBe(true)
  })
})

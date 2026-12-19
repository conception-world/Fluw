import { beforeEach, describe, expect, it, vi } from 'vitest'

const setAuto = vi.hoisted(() => vi.fn(async () => null))
const setOperator = vi.hoisted(() => vi.fn(async () => null))
vi.mock('./ipc', async (original) => ({ ...(await original<object>()), chatSetAuto: setAuto, chatSetOperator: setOperator }))

import { auto, prepare } from './auto.svelte'
import type { ChatMeta } from '../chat/types'

const meta = (p: Partial<ChatMeta> = {}) => ({ id: 'a', operator: 'claude', model: '', effort: '', auto: null, ...p }) as ChatMeta

describe('prepare with a role', () => {
  beforeEach(() => {
    setAuto.mockClear()
    setOperator.mockClear()
    auto.on = {}
    auto.roles = [{ name: 'tester', description: '', from: '.fluw/agents/tester.md', operator: 'codex', model: null, body: 'You test.' }]
  })
  it('keeps Auto on with a role note when the chat is in Auto', async () => {
    const text = await prepare(meta({ auto: { rule: 'Bug', reason: 'x' } }), '@tester go', false, [])
    expect(text).toBe('You test.\n\n@tester go')
    expect(setAuto).toHaveBeenCalledWith('a', { rule: 'Role', reason: 'Role @tester' })
    expect(setOperator).toHaveBeenCalledWith('a', 'codex', null, null)
  })
  it('does not touch the auto note when the chat is not in Auto', async () => {
    await prepare(meta(), '@tester go', false, [])
    expect(setAuto).not.toHaveBeenCalled()
  })
})

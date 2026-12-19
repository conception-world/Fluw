import { describe, expect, it, vi } from 'vitest'

const create = vi.hoisted(() => vi.fn(async () => ({ id: 'fresh', sessionId: null, status: 'idle' })))
vi.mock('./ipc', async (original) => ({ ...(await original<object>()), chatCreate: create, chatTranscript: vi.fn(async () => []), chatSeen: vi.fn() }))

import { chats, conv, isUnused, newChat } from './state.svelte'
import type { ChatMeta } from './types'

const meta = (over: Partial<ChatMeta>) => ({ id: 'a', sessionId: null, status: 'idle', ...over }) as ChatMeta

describe('new chat', () => {
  it('counts a chat as unused only before anything was sent', () => {
    expect(isUnused(meta({}), [], false)).toBe(true)
    expect(isUnused(meta({ sessionId: 's1' }), [], false)).toBe(false)
    expect(isUnused(meta({ status: 'running' }), [], false)).toBe(false)
    expect(isUnused(meta({}), [{}], false)).toBe(false)
    expect(isUnused(meta({}), [], true)).toBe(false)
    expect(isUnused(null, [], false)).toBe(false)
  })

  it('stays on an unused chat instead of making another', async () => {
    chats.list = [meta({})]
    chats.current = 'a'
    conv.raw = []
    conv.loading = false
    await newChat()
    expect(create).not.toHaveBeenCalled()
    expect(chats.current).toBe('a')
    expect(chats.list).toHaveLength(1)
  })

  it('makes a new chat when the current one was used', async () => {
    chats.list = [meta({ sessionId: 's1' })]
    chats.current = 'a'
    await newChat()
    expect(create).toHaveBeenCalledTimes(1)
    expect(chats.current).toBe('fresh')
  })
})

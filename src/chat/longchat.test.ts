import { beforeEach, describe, expect, it, vi } from 'vitest'

const mark = vi.hoisted(() => vi.fn(async (_id: string, _tokens: number) => null as number | null))
vi.mock('./ipc', async (original) => ({ ...(await original<object>()), chatMarkLong: mark }))

import { settings } from '../settings/store.svelte'
import { empty } from './reduce'
import { chats, checkLongChat, conv } from './state.svelte'
import type { ChatMeta } from './types'

const setup = (tokens: number, loaded: boolean) => {
  chats.list = [{ id: 'a', contextTokens: tokens } as ChatMeta]
  chats.current = 'a'
  conv.value = empty()
  conv.loading = false
  settings.loaded = loaded
  settings.value = { ...settings.value, warnTokens: 1_500_000 }
}

describe('checkLongChat', () => {
  beforeEach(() => mark.mockClear())
  it('does nothing below the limit', () => {
    setup(1_000_000, true)
    checkLongChat()
    expect(mark).not.toHaveBeenCalled()
  })
  it('marks the chat once when the limit is passed', async () => {
    setup(1_600_000, true)
    checkLongChat()
    checkLongChat()
    expect(mark).toHaveBeenCalledTimes(1)
    expect(mark).toHaveBeenCalledWith('a', 1_500_000)
    await vi.waitFor(() => expect(conv.value.warned).toBe(true))
    checkLongChat()
    expect(mark).toHaveBeenCalledTimes(1)
  })
  it('waits for the settings to load', () => {
    setup(1_600_000, false)
    checkLongChat()
    expect(mark).not.toHaveBeenCalled()
  })
})

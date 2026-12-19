import { beforeEach, describe, expect, it, vi } from 'vitest'

const transcript = vi.hoisted(() => vi.fn(async (_id: string) => [] as object[]))
vi.mock('./ipc', async (original) => ({ ...(await original<object>()), chatTranscript: transcript }))

import { empty } from './reduce'
import { chats, conv, earlierTexts } from './state.svelte'

describe('earlierTexts', () => {
  beforeEach(() => {
    transcript.mockClear()
    chats.current = 'a'
    conv.value = empty()
    conv.loading = false
    conv.value.items.push({ kind: 'user', text: 'open chat', attachments: [] })
  })
  it('reads the open chat from memory', async () => {
    expect(await earlierTexts('a')).toEqual(['open chat'])
    expect(transcript).not.toHaveBeenCalled()
  })
  it('reads another chat from its own transcript', async () => {
    transcript.mockResolvedValueOnce([{ type: 'fluw_user', text: 'ask @tester' }])
    expect(await earlierTexts('b')).toEqual(['ask @tester'])
    expect(transcript).toHaveBeenCalledWith('b')
  })
})

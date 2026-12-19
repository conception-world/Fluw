import { describe, expect, it } from 'vitest'
import { inbox, nightNote } from './inbox'
import type { ChatMeta, NightItem, NightReport, NightResult } from './types'

const chat = (id: string, p: Partial<ChatMeta> = {}): ChatMeta =>
  ({ id, title: id, created: 1, status: 'idle', unread: false, added: 0, removed: 0, lead: false, summary: '', ...p }) as ChatMeta

const queued = (chat: string, project = 'D:/Game'): NightItem => ({ id: `n-${chat}`, project, chat, title: chat, text: 'go', attachments: [], created: 1 })

const report = (...chats: [string, string][]): NightReport => ({
  started: 1,
  ended: 2,
  results: chats.map(([project, chat]) => ({ project, chat, title: chat, outcome: 'done', summary: '', at: 2 })),
})

const ids = (list: ChatMeta[]) => list.map((c) => c.id)

describe('inbox', () => {
  it('puts waiting chats and idle chats with changes on top, the rest stays in order', () => {
    const list = [
      chat('plain'),
      chat('asks', { status: 'waiting', summary: 'Asks to run selene' }),
      chat('done', { added: 9, removed: 6, unread: true }),
      chat('removed-only', { removed: 3, unread: true }),
      chat('seen', { added: 4 }),
      chat('working', { status: 'running', added: 40 }),
      chat('failed', { status: 'error', added: 2 }),
    ]
    const out = inbox(list, [], null, 'D:/Game')
    expect(out.sections.map((s) => [s.id, s.label, ids(s.items)])).toEqual([
      ['waiting', 'Waiting for you', ['asks']],
      ['ready', 'Ready to review', ['done', 'removed-only']],
    ])
    expect(ids(out.rest)).toEqual(['plain', 'seen', 'working', 'failed'])
  })

  it('shows only sections that have items', () => {
    expect(inbox([chat('a'), chat('b')], [], null, 'D:/Game')).toEqual({ sections: [], rest: [chat('a'), chat('b')] })
  })

  it('adds last night and tonight from the queue and the report of this project only', () => {
    const list = [chat('ran', { added: 120 }), chat('later'), chat('other'), chat('plain')]
    const out = inbox(list, [queued('later'), queued('other', 'D:/Elsewhere')], report(['D:\\Game', 'ran'], ['D:/Elsewhere', 'other']), 'd:/game/', '01:30')
    expect(out.sections.map((s) => [s.id, s.label, ids(s.items)])).toEqual([
      ['night', 'Last night', ['ran']],
      ['tonight', 'Tonight · 01:30', ['later']],
    ])
    expect(ids(out.rest)).toEqual(['other', 'plain'])
  })

  it('never repeats a chat across sections', () => {
    const both = chat('both', { status: 'waiting', added: 3 })
    const ran = chat('ran', { added: 5 })
    const queuedReady = chat('queued', { added: 1, unread: true })
    const out = inbox([both, ran, queuedReady], [queued('both'), queued('queued')], report(['D:/Game', 'both'], ['D:/Game', 'ran']), 'D:/Game')
    expect(out.sections.map((s) => [s.id, ids(s.items)])).toEqual([
      ['night', ['ran']],
      ['waiting', ['both']],
      ['tonight', ['queued']],
    ])
    expect(out.rest).toEqual([])
    const seen = out.sections.flatMap((s) => ids(s.items))
    expect(new Set(seen).size).toBe(seen.length)
  })

  it('labels tonight with the start time, 23:00 when none is given', () => {
    expect(inbox([chat('later')], [queued('later')], null, 'D:/Game').sections[0].label).toBe('Tonight · 23:00')
  })

  it('turns each night outcome into a dot, a stopped flag and a summary line', () => {
    const at = new Date(2026, 11, 17, 2, 14).getTime()
    const r = (outcome: NightResult['outcome'], summary = 'Did it'): NightResult => ({ project: 'D:/Game', chat: 'a', title: 'a', outcome, summary, at })
    expect(nightNote(r('done'), 80)).toEqual({ dot: 'unread', stopped: false, line: 'Did it' })
    expect(nightNote(r('error', 'Claude Code crashed'), 80)).toEqual({ dot: 'error', stopped: false, line: 'Claude Code crashed' })
    expect(nightNote(r('ceiling'), 70)).toEqual({ dot: 'waiting', stopped: true, line: 'Stopped at the 70% usage ceiling' })
    expect(nightNote({ ...r('ceiling'), ceiling: 65 }, 80).line).toBe('Stopped at the 65% usage ceiling')
    expect(nightNote(r('time'), 80)).toEqual({ dot: 'waiting', stopped: true, line: 'Out of night time' })
    expect(nightNote(r('needsYou'), 80)).toEqual({ dot: 'waiting', stopped: true, line: 'Waiting for you since 02:14' })
  })
})

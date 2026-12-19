import { describe, expect, it } from 'vitest'
import type { Branch, LogEntry } from './ipc'
import { filterBranches, firstLine, firstPage, nextPage, relativeTime, syncLabel } from './model'

const b = (name: string, remote = false): Branch => ({ name, current: false, remote, upstream: null })
const e = (sha: string): LogEntry => ({ sha, short: sha, subject: '', author: '', time: 0 })

describe('filterBranches', () => {
  const list = [b('origin/main', true), b('fix/dash'), b('main'), b('origin/release', true)]
  it('puts locals before remotes', () => {
    expect(filterBranches(list, '').branches.map((x) => x.name)).toEqual(['fix/dash', 'main', 'origin/main', 'origin/release'])
  })
  it('filters case-insensitively', () => {
    expect(filterBranches(list, 'MAIN').branches.map((x) => x.name)).toEqual(['main', 'origin/main'])
  })
  it('offers create only when no name matches exactly', () => {
    expect(filterBranches(list, 'main').create).toBeNull()
    expect(filterBranches(list, 'mai').create).toBe('mai')
    expect(filterBranches(list, '  ').create).toBeNull()
  })
})

describe('relativeTime', () => {
  const now = 1_000_000
  it('formats units', () => {
    expect(relativeTime(now - 10, now)).toBe('just now')
    expect(relativeTime(now - 120, now)).toBe('2m ago')
    expect(relativeTime(now - 7200, now)).toBe('2h ago')
    expect(relativeTime(now - 3 * 86400, now)).toBe('3d ago')
    expect(relativeTime(now - 14 * 86400, now)).toBe('2w ago')
    expect(relativeTime(now - 90 * 86400, now)).toBe('3mo ago')
    expect(relativeTime(now - 800 * 86400, now)).toBe('2y ago')
    expect(relativeTime(now + 50, now)).toBe('just now')
  })
})

describe('firstLine', () => {
  it('takes the first non-empty line', () => {
    expect(firstLine('\n  fatal: no remote\nhint: more')).toBe('fatal: no remote')
    expect(firstLine(new Error('boom'))).toBe('boom')
    expect(firstLine('')).toBe('Something went wrong')
  })
})

describe('pages', () => {
  it('knows when more may exist', () => {
    const p = firstPage([e('a'), e('b')], 2)
    expect(p.more).toBe(true)
    const q = nextPage(p, [e('c')], 2)
    expect(q.items.map((x) => x.sha)).toEqual(['a', 'b', 'c'])
    expect(q.more).toBe(false)
  })
})

describe('syncLabel', () => {
  it('publishes when there is no upstream', () => {
    expect(syncLabel(null)).toBe('Publish branch')
    expect(syncLabel('origin/main')).toBe('Sync')
  })
})

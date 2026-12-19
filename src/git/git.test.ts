import { describe, expect, it } from 'vitest'
import type { RepoStatus } from './ipc'
import { binaryMessage, canCommit, commitLabel, counts, sections, statusLetter } from './git.svelte'

const file = (path: string, status: 'modified' | 'conflicted' = 'modified') => ({ path, from: null, status })
const status = (p: Partial<RepoStatus>): RepoStatus => ({ branch: 'main', upstream: null, ahead: 0, behind: 0, operation: null, staged: [], changes: [], conflicts: [], ...p })

describe('git state', () => {
  it('labels the commit button by what is staged', () => {
    expect(commitLabel(status({ changes: [file('a')] }))).toBe('Commit all')
    expect(commitLabel(status({ staged: [file('a')] }))).toBe('Commit')
    expect(commitLabel(null)).toBe('Commit')
  })
  it('groups non-empty sections in order', () => {
    const s = status({ staged: [file('a')], conflicts: [file('c', 'conflicted')] })
    expect(sections(s).map((x) => x.id)).toEqual(['conflicts', 'staged'])
    expect(sections(null)).toEqual([])
  })
  it('counts', () => {
    expect(counts(status({ staged: [file('a')], changes: [file('b'), file('c')] }))).toEqual({ conflicts: 0, staged: 1, changes: 2, total: 3 })
    expect(counts(null).total).toBe(0)
  })
  it('allows commit only with a message, work and no conflicts', () => {
    const s = status({ changes: [file('a')] })
    expect(canCommit(s, 'msg')).toBe(true)
    expect(canCommit(s, '  ')).toBe(false)
    expect(canCommit(status({}), 'msg')).toBe(false)
    expect(canCommit(status({ changes: [file('a')], conflicts: [file('c', 'conflicted')] }), 'msg')).toBe(false)
  })
  it('letters and binary messages', () => {
    expect(statusLetter('untracked')).toBe('U')
    expect(statusLetter('conflicted')).toBe('!')
    expect(binaryMessage('a/pet.png')).toBe('Binary file')
    expect(binaryMessage('a/big.json')).toBe('File is too large to compare')
  })
})

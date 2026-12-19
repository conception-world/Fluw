import { describe, expect, it } from 'vitest'
import { formatBytes, support } from './rules'
import type { RuleFile } from './ipc'

const file = (over: Partial<RuleFile>): RuleFile => ({ path: 'CLAUDE.md', label: 'CLAUDE.md', scope: 'project', readers: ['claude', 'free'], bytes: 1, mirror: false, ...over })

describe('rules', () => {
  it('formats sizes', () => {
    expect(formatBytes(800)).toBe('800 B')
    expect(formatBytes(2150)).toBe('2.1 KB')
    expect(formatBytes(18432)).toBe('18 KB')
    expect(formatBytes(6144)).toBe('6 KB')
  })
  it('writes the support line', () => {
    expect(support(file({}))).toBe('project · read by Claude Code and Free')
    expect(support(file({ readers: ['codex'], mirror: true }))).toBe('project · read by Codex · copy of CLAUDE.md')
    expect(support(file({ scope: 'global', readers: ['codex'] }))).toBe('global · read by Codex')
  })
})

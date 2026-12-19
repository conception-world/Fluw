import { describe, expect, it } from 'vitest'
import { introduced, mentionedRole, roleOperator, withRole, type Role } from './roles'

const role = (p: Partial<Role> = {}): Role => ({ name: 'tester', description: '', from: '.fluw/agents/tester.md', operator: null, model: null, body: 'You test.', ...p })

describe('mentionedRole', () => {
  it('finds a known role after whitespace or at the start', () => {
    expect(mentionedRole('@tester run it', ['tester'])).toBe('tester')
    expect(mentionedRole('ask @Tester now', ['tester'])).toBe('tester')
  })
  it('ignores unknown names, emails and paths', () => {
    expect(mentionedRole('@other', ['tester'])).toBeNull()
    expect(mentionedRole('a@tester.com', ['tester'])).toBeNull()
  })
})

describe('withRole', () => {
  it('claude with a .claude role uses the native subagent', () => {
    expect(withRole(role({ from: '.claude/agents/tester.md' }), 'hey @tester go', 'claude', true)).toBe('hey @agent-tester go')
  })
  it('puts the body before the first message for fluw roles and for codex and free', () => {
    expect(withRole(role(), '@tester go', 'claude', true)).toBe('You test.\n\n@tester go')
    expect(withRole(role({ from: '.claude/agents/tester.md' }), '@tester go', 'codex', true)).toBe('You test.\n\n@tester go')
    expect(withRole(role(), '@tester go', 'free', true)).toBe('You test.\n\n@tester go')
  })
  it('does not repeat the body after the first message', () => {
    expect(withRole(role(), '@tester again', 'codex', false)).toBe('@tester again')
  })
})

describe('introduced', () => {
  it('is true when an earlier message mentioned the role', () => {
    expect(introduced(role(), ['hi', 'ask @tester'])).toBe(true)
    expect(introduced(role(), ['hi'])).toBe(false)
  })
})

describe('roleOperator', () => {
  it('uses the role operator, else claude for .claude roles, else the current one', () => {
    expect(roleOperator(role({ operator: 'codex' }), 'claude')).toBe('codex')
    expect(roleOperator(role({ from: '.claude/agents/t.md' }), 'codex')).toBe('claude')
    expect(roleOperator(role(), 'codex')).toBe('codex')
  })
})

import { describe, expect, it } from 'vitest'
import { effortsOf, modelsOf, operatorItems, operatorTip, toModels } from './operator'
import { CODEX_LOCK_TIP, lockTip } from './composer'
import { empty, reduce } from './reduce'
import { diff, describe as describeTool } from './tools'
import type { Tool } from './types'

describe('operator', () => {
  it('disables a missing CLI with a hint', () => {
    expect(operatorItems({ claude: true, codex: false })).toEqual([
      { id: 'claude', label: 'Claude Code', disabled: false, hint: '' },
      { id: 'codex', label: 'Codex', disabled: true, hint: "Codex isn't installed" },
      { id: 'free', label: 'Free', disabled: false, hint: 'Free models through the built-in router' },
    ])
    expect(operatorItems({ claude: false }).find((o) => o.id === 'free')).toEqual({ id: 'free', label: 'Free', disabled: true, hint: "Claude Code isn't installed" })
    expect(operatorItems({}).every((o) => !o.disabled)).toBe(true)
  })

  it('shows the models and efforts of the current operator', () => {
    const claude = [{ value: 'opus', displayName: 'Opus', description: '', efforts: ['low'] }]
    const codex = toModels([
      { id: 'sol', label: 'Sol', efforts: ['low', 'medium'] },
      { id: 'astra', label: 'Astra', efforts: ['xhigh'] },
    ])
    expect(modelsOf('claude', claude, codex)).toBe(claude)
    expect(modelsOf('codex', claude, codex)).toBe(codex)
    expect(effortsOf('codex', '', codex, ['a'])).toEqual(['low', 'medium'])
    expect(effortsOf('codex', 'astra', codex, ['a'])).toEqual(['xhigh'])
    expect(effortsOf('codex', '', [], ['a'])).toEqual([])
    expect(effortsOf('claude', 'zzz', claude, ['a'])).toEqual(['a'])
    expect(operatorTip('codex')).toBe('Operator: Codex')
  })

  it('explains the place lock for Codex', () => {
    expect(lockTip(10, false, 'codex')).toBe(CODEX_LOCK_TIP)
    expect(lockTip(null, false, 'codex')).toBeNull()
  })

  it('notes the switch in the conversation', () => {
    const c = empty()
    reduce(c, { type: 'fluw_operator', operator: 'codex', label: 'Codex' })
    expect(c.items).toEqual([{ kind: 'notice', tone: 'info', text: 'Switched to Codex' }])
  })

  it('reads a Codex patch as a file diff', () => {
    const tool: Tool = {
      kind: 'tool',
      id: 'p',
      name: 'ApplyPatch',
      images: [],
      input: {
        changes: [
          { path: 'D:/g/a.luau', kind: { type: 'update' }, diff: '--- a\n+++ b\n-1\n+2' },
          { path: 'D:/g/b.luau', kind: { type: 'add' }, diff: 'x\ny\n' },
        ],
      },
    }
    expect(diff(tool)).toEqual([
      { sign: '-', text: '1' },
      { sign: '+', text: '2' },
      { sign: '+', text: 'x' },
      { sign: '+', text: 'y' },
    ])
    expect(describeTool(tool)).toMatchObject({ verb: 'Edited', target: 'a.luau, b.luau' })
  })
})

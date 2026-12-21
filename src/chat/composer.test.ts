import { describe, expect, it } from 'vitest'
import { agentMeta, applySuggestion, warmGate, shortPaths, contextLevel, contextShare, contextTip, tasksTip, commandItems, DEFAULT_EFFORTS, effortsFor, effortTip, lockTip, modeTip, nextMode, queuedLabel, sendButton } from './composer'

describe('composer', () => {
  it('measures context share and level', () => {
    expect(contextShare(0, 200000)).toBeNull()
    expect(contextShare(50000, 0)).toBeNull()
    expect(contextShare(50000, 200000)).toBe(0.25)
    expect(contextShare(300000, 200000)).toBe(1)
    expect(contextLevel(0.5)).toBe('ok')
    expect(contextLevel(0.8)).toBe('warn')
    expect(contextLevel(0.95)).toBe('bad')
    expect(contextTip(36400, 200000)).toBe('Context: 18% · 36k of 200k tokens')
  })

  it('describes a running subagent', () => {
    expect(shortPaths('Reading D:\\Fluw\\src\\chat\\types.ts', 'd:\\Fluw')).toBe('Reading src/chat/types.ts')
    expect(shortPaths('Finding *', 'D:/Fluw')).toBe('Finding *')
    expect(shortPaths('Reading C:/x.ts', '')).toBe('Reading C:/x.ts')
    const run = { id: 'a', type: 'Explore', description: 'Scan', background: false, start: 0, activity: '', tools: 1, tokens: 0 }
    expect(agentMeta(run)).toBe('1 tool use')
    expect(agentMeta({ ...run, tools: 0 })).toBe('')
    expect(agentMeta({ ...run, tools: 2, tokens: 33649, background: true })).toBe('2 tool uses · 34k tokens · Background')
  })

  it('describes background tasks', () => {
    expect(tasksTip([{ id: 'b', type: 'local_bash', description: 'Build', start: 0 }])).toBe('1 background task: Build')
    expect(tasksTip([{ id: 'a', type: 'local_bash', description: '', start: 0 }, { id: 'b', type: 'x', description: 'Ping', start: 0 }])).toBe('2 background tasks: local_bash · Ping')
  })

  it('cycles modes', () => {
    expect(nextMode('default')).toBe('acceptEdits')
    expect(nextMode('auto')).toBe('default')
  })
  it('lists efforts', () => {
    const models = [
      { value: 'a', displayName: 'A', description: '', efforts: ['low'] },
      { value: 'b', displayName: 'B', description: '', efforts: [] },
    ]
    expect(effortsFor('a', models)).toEqual(['low'])
    expect(effortsFor('b', models)).toEqual([])
    expect(effortsFor('', models)).toEqual(DEFAULT_EFFORTS)
  })
  it('labels tooltips', () => {
    expect(effortTip('high')).toBe('Effort: High')
    expect(effortTip('')).toBe('Effort: Default')
    expect(modeTip('plan')).toBe('Mode: Plan')
  })
  it('labels the studio lock only with a place', () => {
    expect(lockTip(null, false)).toBeNull()
    expect(lockTip(null, true)).toBeNull()
    expect(lockTip(4242, false)).toBe('Studio locked to place 4242')
    expect(lockTip(4242, true)).toBe('Studio unlocked')
  })
  it('replaces the trigger range', () => {
    expect(applySuggestion('see @sr tail', 4, 7, '@src/a.ts')).toEqual({ text: 'see @src/a.ts tail', caret: 13 })
    expect(applySuggestion('see @sr', 4, 7, '@src/a.ts')).toEqual({ text: 'see @src/a.ts ', caret: 14 })
    expect(applySuggestion('/co', 0, 3, '/compact')).toEqual({ text: '/compact ', caret: 9 })
  })
  it('adds remote once', () => {
    expect(commandItems([]).map((i) => i.name)).toEqual(['remote'])
    expect(commandItems([{ name: 'remote', description: '', hint: '', kind: 'builtin' }])).toHaveLength(1)
  })
  it('labels queued rows', () => {
    expect(queuedLabel('a\n  b', 0)).toBe('a b')
    expect(queuedLabel('', 2)).toBe('2 attachments')
  })

  it('turns send into queue for tonight while the moon is on, even mid-turn', () => {
    expect(sendButton(false, false, '23:00')).toEqual({ kind: 'send', tip: 'Send' })
    expect(sendButton(false, true, '23:00')).toEqual({ kind: 'stop', tip: 'Stop' })
    expect(sendButton(true, false, '01:30')).toEqual({ kind: 'queue', tip: 'Run tonight at 01:30' })
    expect(sendButton(true, true, '23:00')).toEqual({ kind: 'queue', tip: 'Run tonight at 23:00' })
  })

  it('warms each chat at most once a minute while typing', () => {
    const due = warmGate(60_000)
    expect(due('a', 0)).toBe(true)
    expect(due('a', 59_999)).toBe(false)
    expect(due('b', 59_999)).toBe(true)
    expect(due('a', 60_000)).toBe(true)
  })
})

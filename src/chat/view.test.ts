import { describe, expect, it } from 'vitest'
import { RESUME_TEXT, atEnd, blocks, clip, elapsed, fileTarget, planLeft, planStopped, stepsLabel, turns } from './view'
import type { Item, Todo, Tool } from './types'

describe('atEnd', () => {
  it('sticks within 24px of the bottom', () => {
    expect(atEnd(776, 200, 1000)).toBe(true)
    expect(atEnd(750, 200, 1000)).toBe(false)
  })
})

describe('elapsed', () => {
  it('formats seconds and minutes', () => {
    expect(elapsed(12_400)).toBe('12s')
    expect(elapsed(65_000)).toBe('1m 05s')
    expect(elapsed(-5)).toBe('0s')
  })
})

describe('clip', () => {
  it('cuts long results', () => {
    expect(clip('abc')).toBe('abc')
    expect(clip('x'.repeat(4001))).toBe('x'.repeat(4000) + '…')
  })
})

describe('fileTarget', () => {
  const files = ['package.json', 'src/main.ts', 'src/my file.ts']
  it('resolves known and prefixed paths against the project', () => {
    expect(fileTarget('src/a.ts', files, 'D:/G')).toBe('D:/G/src/a.ts')
    expect(fileTarget('./x.ts', files, 'D:\\G\\')).toBe('D:/G/x.ts')
    expect(fileTarget('package.json', files, 'D:/G')).toBe('D:/G/package.json')
    expect(fileTarget('src/a.ts#L3', files, 'D:/G')).toBe('D:/G/src/a.ts')
  })
  it('decodes names and strips line suffixes', () => {
    expect(fileTarget('src/my%20file.ts', files, 'D:/G')).toBe('D:/G/src/my file.ts')
    expect(fileTarget('src/a.ts:12', files, 'D:/G')).toBe('D:/G/src/a.ts')
    expect(fileTarget('src/a.ts:12:5', files, 'D:/G')).toBe('D:/G/src/a.ts')
    expect(fileTarget('src/%E0%A4%A', files, 'D:/G')).toBeNull()
  })
  it('allows absolute paths only inside the project', () => {
    expect(fileTarget('D:/G/src/x.ts', files, 'D:/G')).toBe('D:/G/src/x.ts')
    expect(fileTarget('D:\\G\\src\\x.ts', files, 'D:/G')).toBe('D:/G/src/x.ts')
    expect(fileTarget('C:/Windows/system32/cmd.exe', files, 'D:/G')).toBeNull()
    expect(fileTarget('/etc/passwd', files, 'D:/G')).toBeNull()
  })
  it('rejects traversal, urls and unknown names', () => {
    expect(fileTarget('src/../../x', files, 'D:/G')).toBeNull()
    expect(fileTarget('D:/G/../x.ts', files, 'D:/G')).toBeNull()
    expect(fileTarget('https://a.com', files, 'D:/G')).toBeNull()
    expect(fileTarget('mailto:a@b.c', files, 'D:/G')).toBeNull()
    expect(fileTarget('#top', files, 'D:/G')).toBeNull()
    expect(fileTarget('notes.txt', files, 'D:/G')).toBeNull()
  })
})

describe('blocks', () => {
  const tool = (name: string, input: Record<string, unknown>, result?: string): Item => ({ kind: 'tool', id: name, name, input, result, images: [] })
  it('puts steps together and diff cards apart', () => {
    const items: Item[] = [
      { kind: 'text', text: 'a' },
      tool('Bash', { command: 'x' }, ''),
      { kind: 'thinking', text: 't' },
      tool('Write', { file_path: 'a.luau', content: 'x' }, 'ok'),
      tool('Bash', { command: 'y' }, ''),
    ]
    const kinds = blocks(items).map((b) => (b.kind === 'steps' ? `steps${b.rows.length}` : b.row.kind))
    expect(kinds).toEqual(['text', 'steps2', 'tool', 'steps1'])
  })
  it('keeps a failed edit as a step', () => {
    const failed: Item = { kind: 'tool', id: 'e', name: 'Edit', input: { file_path: 'a', old_string: 'x', new_string: 'y' }, result: 'no', error: true, images: [] }
    expect(blocks([failed])[0].kind).toBe('steps')
  })
})

describe('turns', () => {
  const tool = (id: string): Item => ({ kind: 'tool', id, name: 'Bash', input: { command: id }, result: '', images: [] })
  const user = (text: string): Item => ({ kind: 'user', text, attachments: [] })
  it('counts every step of a turn and marks where its steps start', () => {
    const list = blocks([user('a'), tool('1'), { kind: 'thinking', text: 't' }, { kind: 'text', text: 'x' }, tool('2'), user('b'), { kind: 'text', text: 'y' }])
    const t = turns(list)
    expect(t.turn).toEqual([0, 0, 0, 0, 4, 4])
    expect(t.first).toEqual({ 0: 1 })
    expect(t.count).toEqual({ 0: 3 })
  })
  it('counts the tools inside a group one by one', () => {
    const group = { kind: 'group' as const, tools: [tool('1'), tool('2'), tool('3')] as Tool[], label: 'Ran 3 commands' }
    expect(turns(blocks([user('a'), group, tool('4')])).count[0]).toBe(4)
    expect(stepsLabel(1)).toBe('1 step')
    expect(stepsLabel(3)).toBe('3 steps')
  })
})

describe('planLeft', () => {
  const todos: Todo[] = [
    { content: 'a', status: 'completed' },
    { content: 'b', status: 'in_progress' },
    { content: 'c', status: 'pending' },
  ]

  it('counts the steps left when a lead chat stopped', () => {
    expect(planLeft(true, 'idle', todos)).toBe(2)
    expect(planLeft(true, 'error', todos)).toBe(2)
  })

  it('hides while the agent works, outside lead chats and when the plan is done', () => {
    expect(planLeft(true, 'running', todos)).toBe(0)
    expect(planLeft(true, 'waiting', todos)).toBe(0)
    expect(planLeft(false, 'idle', todos)).toBe(0)
    expect(planLeft(true, 'idle', [{ content: 'a', status: 'completed' }])).toBe(0)
    expect(planLeft(true, 'idle', [])).toBe(0)
  })

  it('says how many steps are left and what Resume sends', () => {
    expect(planStopped(2)).toBe('Plan stopped with 2 steps left')
    expect(planStopped(1)).toBe('Plan stopped with 1 step left')
    expect(RESUME_TEXT).toBe('Continue the plan from where it stopped. Check what is already done before you start.')
  })
})

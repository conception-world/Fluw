import { describe as suite, expect, it } from 'vitest'
import { empty } from './reduce'
import { activity, answers, describe, diff, isAgent, relative, rows, tally } from './tools'
import type { Item, Tool } from './types'

const tool = (name: string, input: Record<string, unknown> = {}, extra: Partial<Tool> = {}): Tool => ({
  kind: 'tool',
  id: name + Math.random(),
  name,
  input,
  images: [],
  ...extra,
})
const done = (name: string, input: Record<string, unknown> = {}) => tool(name, input, { result: 'ok' })

suite('describe', () => {
  it('maps the built-in tools', () => {
    expect(describe(tool('Read', { file_path: 'a/b.ts' }))).toEqual({ icon: 'file', verb: 'Read', target: 'a/b.ts', file: 'a/b.ts' })
    expect(describe(tool('MultiEdit', { file_path: 'x' })).verb).toBe('Edited')
    expect(describe(tool('Write', { file_path: 'x' })).verb).toBe('Created')
    expect(describe(tool('Bash', { command: 'ls' }))).toEqual({ icon: 'terminal', verb: 'Ran', target: 'ls', code: true })
    expect(describe(tool('Grep', { pattern: 'foo' }))).toMatchObject({ verb: 'Searched for', code: true })
    expect(describe(tool('Glob', { pattern: '*.ts' }))).toMatchObject({ verb: 'Listed', code: true })
    expect(describe(tool('WebFetch', { url: 'http://x' }))).toMatchObject({ icon: 'globe', verb: 'Fetched', target: 'http://x' })
    expect(describe(tool('WebSearch', { query: 'q' })).verb).toBe('Searched the web for')
  })
  it('handles agents, mcp and unknown tools', () => {
    expect(describe(tool('Task', { prompt: 'first\nsecond' }))).toMatchObject({ icon: 'bot', verb: 'Subagent', target: 'first' })
    expect(describe(tool('Agent', { description: 'd', prompt: 'p' })).target).toBe('d')
    expect(describe(tool('mcp__roblox__execute_luau'))).toMatchObject({ icon: 'plug', verb: 'roblox', target: 'execute_luau' })
    expect(describe(tool('Foo', { path: '/p', pattern: 'z' }))).toMatchObject({ icon: 'list', verb: 'Foo', target: '/p' })
    expect(isAgent(tool('Workflow'))).toBe(true)
    expect(isAgent(tool('Read'))).toBe(false)
  })
})

suite('fluw steps', () => {
  it('reads show the note, board or canvas name', () => {
    expect(describe(tool('mcp__fluw__note_read', { path: 'Notes/Shop UI.md' }))).toEqual({ icon: 'note', verb: 'Read note', target: 'Shop UI' })
    expect(describe(tool('mcp__fluw__note_read', { path: 'Workspace/Vault/Lore.md' }))).toMatchObject({ icon: 'book', target: 'Lore' })
    expect(describe(tool('mcp__fluw__board_read', { path: 'Kanban/Update 3.md' }))).toMatchObject({ icon: 'kanban', verb: 'Read board', target: 'Update 3' })
    expect(describe(tool('mcp__fluw__canvas_read', { path: 'Canvas/Shop flow.canvas' }))).toMatchObject({ icon: 'canvas', target: 'Shop flow' })
    expect(describe(tool('mcp__fluw__workspace_list', { tool: 'kanban' }))).toMatchObject({ icon: 'layers', verb: 'Listed', target: 'Kanban' })
  })
  it('writes show the line the tool returned', () => {
    const added = tool('mcp__fluw__board_add_card', { path: 'Kanban/Update 3.md' }, { result: 'Added card "Shop UI" to Update 3 / To do' })
    expect(describe(added)).toEqual({ icon: 'kanban', verb: 'Added card "Shop UI" to Update 3 / To do', target: '' })
    expect(describe(tool('mcp__fluw__board_move_card', { path: 'Kanban/Update 3.md' }))).toMatchObject({ verb: 'Changing board', target: 'Update 3' })
    expect(describe(tool('mcp__fluw__present_images', { paths: ['a.png', 'b.png', 'c.png'] }))).toEqual({ icon: 'image', verb: 'Showing', target: '3 images' })
    expect(describe(tool('mcp__fluw__present_model', { path: 'D:\\Art\\chest.glb' }, { result: '{"action":"keep"}' }))).toEqual({ icon: 'box', verb: 'Showed', target: 'chest.glb' })
    expect(activity({ ...empty(), working: true, items: [tool('mcp__fluw__note_write', { path: 'Notes/a.md' })] })).toBe('Writing note')
    const review = { kind: 'present' as const, requestId: 'r', model: false, title: 'Icon', paths: ['a.png'], note: '', state: 'open' as const }
    expect(activity({ ...empty(), working: true, items: [tool('mcp__fluw__present_images', { paths: ['a.png'] }), review] })).toBe('Waiting for you')
  })
})

suite('rows', () => {
  it('groups runs of two or more reads', () => {
    const r = rows([done('Read'), done('Read'), done('Edit'), done('Read')])
    expect(r.map((x) => x.kind)).toEqual(['group', 'tool', 'tool'])
    expect((r[0] as { label: string }).label).toBe('Read 2 files')
  })
  it('labels mixed groups and ignores failed or unfinished reads', () => {
    const r = rows([done('Read'), done('Read'), done('Read'), done('Grep'), done('Glob'), done('WebFetch')])
    expect((r[0] as { label: string }).label).toBe('Read 3 files, searched 2 times, 1 other')
    const r2 = rows([done('Read'), tool('Read', {}, { result: 'x', error: true }), done('Read')])
    expect(r2.every((x) => x.kind === 'tool')).toBe(true)
    expect(rows([done('Read'), tool('Read')]).every((x) => x.kind === 'tool')).toBe(true)
  })
  it('breaks on any other item and groups read-only mcp tools', () => {
    const items: Item[] = [done('mcp__s__get_x'), { kind: 'text', text: 'a' }, done('mcp__s__list_y'), done('mcp__s__script_read')]
    const r = rows(items)
    expect(r.map((x) => x.kind)).toEqual(['tool', 'text', 'group'])
  })
})

suite('diff', () => {
  it('builds lines from edits and writes', () => {
    const e = diff(tool('Edit', { old_string: 'a\nb\n', new_string: 'c' }))!
    expect(e).toEqual([{ sign: '-', text: 'a' }, { sign: '-', text: 'b' }, { sign: '+', text: 'c' }])
    expect(tally(e)).toEqual({ added: 1, removed: 2 })
    const m = diff(tool('MultiEdit', { edits: [{ old_string: 'a', new_string: 'b' }, { old_string: '', new_string: 'c' }] }))!
    expect(m).toHaveLength(3)
    expect(diff(tool('Write', { content: 'x\ny\n' }))).toEqual([{ sign: '+', text: 'x' }, { sign: '+', text: 'y' }])
    expect(diff(tool('Write', { content: '' }))).toEqual([])
    expect(diff(tool('Bash'))).toBeNull()
  })
})

suite('activity', () => {
  const conv = (items: Item[], over = {}) => ({ ...empty(), working: true, items, ...over })
  it('is null when idle', () => expect(activity({ ...empty(), items: [tool('Read')] })).toBeNull())
  it('describes the unfinished tool', () => {
    expect(activity(conv([tool('Read', { file_path: 'D:\\a\\b.ts' })]))).toBe('Reading b.ts')
    expect(activity(conv([tool('Edit', { file_path: 'a/b.ts' })]))).toBe('Editing b.ts')
    expect(activity(conv([tool('Write', { file_path: 'a/c.ts' })]))).toBe('Creating c.ts')
    expect(activity(conv([tool('Bash', { command: 'x'.repeat(60) })]))).toBe('Running ' + 'x'.repeat(48))
    expect(activity(conv([tool('Grep', { pattern: 'p' })]))).toBe('Searching for p')
    expect(activity(conv([tool('Task')]))).toBe('Running a subagent')
    expect(activity(conv([tool('mcp__roblox__x')]))).toBe('Using roblox')
  })
  it('falls back to live state', () => {
    expect(activity(conv([done('Read')], { live: { text: '', thinking: 't' } }))).toBe('Thinking')
    expect(activity(conv([], { live: { text: 'w', thinking: 't' } }))).toBe('Writing')
    expect(activity(conv([{ kind: 'ask', requestId: 'r', tool: 'Bash', input: {}, state: 'open' }]))).toBe('Waiting for you')
    expect(activity(conv([]))).toBe('Working')
  })
})

suite('relative', () => {
  it('strips the root', () => {
    expect(relative('D:\\Fluw\\src\\a.ts', 'D:/Fluw')).toBe('src/a.ts')
    expect(relative('/x/y.ts', 'D:/Fluw')).toBe('/x/y.ts')
  })
})

suite('answers', () => {
  const qs = [
    { question: 'Which?', header: 'Pick', multiSelect: false, options: [{ label: 'A', description: '' }, { label: 'B', description: '' }] },
    { question: 'Many?', header: 'Multi', multiSelect: true, options: [{ label: 'X', description: '' }, { label: 'Y', description: '' }] },
  ]
  it('joins single and multi answers', () => {
    expect(answers(qs, [['B'], ['X', 'Y']], ['', ''])).toEqual({ 'Which?': 'B', 'Many?': 'X, Y' })
  })
  it('lets Other win over the picked option', () => {
    expect(answers(qs, [['A'], ['X']], ['custom', ' '])).toEqual({ 'Which?': 'custom', 'Many?': 'X' })
  })
  it('returns null for an empty questions list', () => {
    expect(answers([], [], [])).toBeNull()
  })
  it('returns null while a question is unanswered', () => {
    expect(answers(qs, [['A'], []], ['', ''])).toBeNull()
  })
})

import { describe, expect, it } from 'vitest'
import { formatTokens, parseTokens } from './tokens'
import { changeLines, middle, toEntry } from './mcp'
import { NIGHT_FIELDS } from './night'
import { findRanges, findSections } from './find'
import { DEFAULT_SETTINGS, tidySettings } from './ipc'

describe('tokens', () => {
  it('formats with a suffix', () => {
    expect(formatTokens(1_500_000)).toBe('1.5M')
    expect(formatTokens(10_000_000)).toBe('10M')
    expect(formatTokens(100_000)).toBe('100K')
    expect(formatTokens(800)).toBe('800')
    expect(formatTokens(999_999)).toBe('1M')
  })
  it('parses the accepted shapes', () => {
    expect(parseTokens('1.5m')).toBe(1_500_000)
    expect(parseTokens('1.5M')).toBe(1_500_000)
    expect(parseTokens('1500000')).toBe(1_500_000)
    expect(parseTokens('1,500,000')).toBe(1_500_000)
    expect(parseTokens('250k')).toBe(250_000)
  })
  it('rejects the rest', () => {
    for (const bad of ['', 'abc', '1.5x', '-3', '1..5m']) expect(parseTokens(bad)).toBeNull()
  })
})

describe('mcp', () => {
  it('splits a command respecting quotes', () => {
    expect(toEntry('blender', 'uvx blender-mcp', '', ['claude'])).toEqual({
      entry: { name: 'blender', kind: 'stdio', command: 'uvx', args: ['blender-mcp'], url: '', env: {}, clis: ['claude'] },
    })
    const quoted = toEntry('n', 'node "C:/my dir/s.mjs" --flag \'a b\'', 'KEY=v=1\n\n OTHER = x ', ['claude', 'codex'])
    expect(quoted).toEqual({ entry: { name: 'n', kind: 'stdio', command: 'node', args: ['C:/my dir/s.mjs', '--flag', 'a b'], url: '', env: { KEY: 'v=1', OTHER: 'x' }, clis: ['claude', 'codex'] } })
  })
  it('turns a url into an http entry', () => {
    expect(toEntry('meshy', ' https://mcp.meshy.ai/mcp ', '', ['codex'])).toEqual({
      entry: { name: 'meshy', kind: 'http', command: '', args: [], url: 'https://mcp.meshy.ai/mcp', env: {}, clis: ['codex'] },
    })
  })
  it('explains what is missing', () => {
    expect(toEntry('', 'uvx a', '', ['claude'])).toEqual({ error: 'Enter a name' })
    expect(toEntry('a b', 'uvx a', '', ['claude'])).toEqual({ error: 'Use letters, digits, - or _ in the name' })
    expect(toEntry('a', '  ', '', ['claude'])).toEqual({ error: 'Enter a command or URL' })
    expect(toEntry('a', 'uvx a', 'NOVALUE', ['claude'])).toEqual({ error: 'Write each variable as NAME=value' })
    expect(toEntry('a', 'uvx a', '', [])).toEqual({ error: 'Pick Claude Code, Codex or both' })
  })
  it('marks the lines that go in and out', () => {
    expect(changeLines('a\nb\nz', 'a\nc\nd\nz')).toEqual([
      { sign: ' ', text: 'a' },
      { sign: '-', text: 'b' },
      { sign: '+', text: 'c' },
      { sign: '+', text: 'd' },
      { sign: ' ', text: 'z' },
    ])
    expect(changeLines('', 'x')).toEqual([{ sign: '+', text: 'x' }])
    expect(changeLines('1\n2\n3\n4\n5\n6\n7\n8', '1\n2\n3\n4\nnew\n5\n6\n7\n8').map((l) => l.text).join('')).toBe('234new567')
  })
  it('shortens long commands in the middle', () => {
    expect(middle('short', 10)).toBe('short')
    expect(middle('cmd.exe /c cd /d %LOCALAPPDATA%\\Roblox && .\\mcp.bat', 24)).toBe('cmd.exe /c … .\\mcp.bat')
  })
})

describe('night fields', () => {
  const [start, ceiling, hours] = NIGHT_FIELDS
  const night = { start: '23:00', ceiling: 80, hours: 8 }

  it('shows the values the way the screen writes them', () => {
    expect(NIGHT_FIELDS.map((f) => [f.label, f.show(night)])).toEqual([
      ['Start at', '23:00'],
      ['Stop at usage', '80%'],
      ['Run for at most', '8h'],
    ])
  })

  it('reads what people type and refuses what is out of range', () => {
    expect(start.parse(' 1:30 ')).toBe('01:30')
    expect(start.parse('23:59')).toBe('23:59')
    expect(start.parse('24:00')).toBeNull()
    expect(start.parse('7')).toBeNull()
    expect(ceiling.parse('75%')).toBe(75)
    expect(ceiling.parse('100')).toBe(100)
    expect(ceiling.parse('0')).toBeNull()
    expect(ceiling.parse('101%')).toBeNull()
    expect(hours.parse('12h')).toBe(12)
    expect(hours.parse('3')).toBe(3)
    expect(hours.parse('13')).toBeNull()
    expect(hours.parse('1.5')).toBeNull()
  })
})

describe('settings search', () => {
  const sections = [
    { id: 'appearance', label: 'Appearance', keywords: ['Interface size', 'Code size', 'zoom'] },
    { id: 'editor', label: 'Editor and terminal', keywords: ['Tab size', 'Word wrap', 'Shell'] },
    { id: 'git', label: 'Git', keywords: ['Name', 'Email', 'GitHub CLI'] },
  ]
  const ids = (q: string) => findSections(sections, q).map((s) => s.id)

  it('keeps every section for an empty query', () => {
    expect(ids('')).toEqual(['appearance', 'editor', 'git'])
    expect(ids('   ')).toEqual(['appearance', 'editor', 'git'])
  })
  it('matches labels and keywords, ignoring case and word order', () => {
    expect(ids('SIZE')).toEqual(['appearance', 'editor'])
    expect(ids('github')).toEqual(['git'])
    expect(ids('size code')).toEqual(['appearance'])
    expect(ids('terminal')).toEqual(['editor'])
  })
  it('drops sections missing any word', () => {
    expect(ids('size github')).toEqual([])
    expect(ids('nothing')).toEqual([])
  })
  it('finds every place a word appears', () => {
    expect(findRanges('Code size and tab size', ['size'])).toEqual([[5, 9], [18, 22]])
    expect(findRanges('Word wrap', ['wr', 'word'])).toEqual([[5, 7], [0, 4]])
    expect(findRanges('Shell', [])).toEqual([])
  })
})

describe('tidySettings', () => {
  it('fills what is missing with the defaults', () => {
    expect(tidySettings({})).toEqual(DEFAULT_SETTINGS)
    expect(tidySettings({ warnTokens: 2_000_000 }).appearance).toEqual({ zoom: 100, codeSize: 13 })
  })
  it('puts invalid values back to their default', () => {
    const bad = { appearance: { zoom: 300, codeSize: 12.5 }, editor: { tabSize: 0, wordWrap: 'yes', shell: 'a\nb' } } as never
    expect(tidySettings(bad)).toMatchObject({ appearance: { zoom: 100, codeSize: 13 }, editor: { tabSize: 4, wordWrap: false, shell: '' } })
  })
  it('keeps valid values at the limits', () => {
    const ok = tidySettings({ appearance: { zoom: 150, codeSize: 11 }, editor: { tabSize: 8, wordWrap: true, shell: 'C:\\x\\bash.exe' } })
    expect(ok.appearance).toEqual({ zoom: 150, codeSize: 11 })
    expect(ok.editor).toEqual({ tabSize: 8, wordWrap: true, shell: 'C:\\x\\bash.exe' })
  })
})

describe('shortcut settings', () => {
  it('keeps rebinds and off, and drops invalid entries', () => {
    const raw = { 'chat.new': null, 'file.save': 'Mod+Alt+K', 'terminal.new': 'Mod+C', 'view.toggleChat': 'K', 'bad id!': 'Mod+K', 'editor.close': 7, 'luau.restart': 'F5' }
    expect(tidySettings({ shortcuts: raw as unknown as Record<string, string | null> }).shortcuts).toEqual({ 'chat.new': null, 'file.save': 'Mod+Alt+K', 'luau.restart': 'F5' })
  })
  it('falls back to no overrides for a wrong type', () => {
    expect(tidySettings({ shortcuts: ['Mod+K'] as unknown as Record<string, string | null> }).shortcuts).toEqual({})
    expect(tidySettings({}).shortcuts).toEqual({})
  })
})

import { describe, expect, it } from 'vitest'
import { languageFor, mergeDraft, selectionBlock, terminalBlock } from './ask'
import { isImageName } from './suggest'

describe('ask', () => {
  it('builds a selection block with path, lines and language', () => {
    expect(selectionBlock('src/a.ts', 3, 5, 'let x = 1')).toBe('`src/a.ts` lines 3–5\n```ts\nlet x = 1\n```')
    expect(selectionBlock('src/a.luau', 7, 7, 'return 1')).toBe('`src/a.luau` line 7\n```luau\nreturn 1\n```')
    expect(selectionBlock('Makefile', 1, 2, 'a')).toBe('`Makefile` lines 1–2\n```\na\n```')
  })

  it('widens the fence around backticks', () => {
    expect(terminalBlock('a ``` b')).toBe('````text\na ``` b\n````')
  })

  it('builds a terminal block', () => {
    expect(terminalBlock('error: boom')).toBe('```text\nerror: boom\n```')
  })

  it('picks the language by extension', () => {
    expect(languageFor('a/b.LUAU')).toBe('luau')
    expect(languageFor('x.lua')).toBe('lua')
    expect(languageFor('x.yml')).toBe('yaml')
    expect(languageFor('x.toml')).toBe('toml')
    expect(languageFor('x.unknown')).toBe('')
    expect(languageFor('.gitignore')).toBe('')
    expect(languageFor('dir.ts/README')).toBe('')
  })

  it('marks images by the composer extension rule', () => {
    expect(isImageName('icon.PNG')).toBe(true)
    expect(isImageName('a.ts')).toBe(false)
  })

  it('appends text after a blank line and skips duplicate attachments', () => {
    const a = { name: 'a.ts', path: '/p/a.ts', image: false }
    const b = { name: 'b.png', path: '/p/b.png', image: true }
    const out = mergeDraft({ text: 'hello', attachments: [a] }, { text: 'block', attachments: [a, b] }, 'append')
    expect(out).toEqual({ text: 'hello\n\nblock', attachments: [a, b] })
    expect(mergeDraft({ text: '', attachments: [] }, { text: 'block', attachments: [] }, 'append').text).toBe('block')
    expect(mergeDraft({ text: 'hello', attachments: [] }, { text: '', attachments: [a] }, 'append').text).toBe('hello')
  })

  it('replaces everything in replace mode', () => {
    const a = { name: 'a.ts', path: '/p/a.ts', image: false }
    expect(mergeDraft({ text: 'old', attachments: [a] }, { text: 'new', attachments: [] }, 'replace')).toEqual({ text: 'new', attachments: [] })
  })
})

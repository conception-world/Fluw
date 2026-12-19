import { describe, expect, test } from 'vitest'
import type { JSONContent } from '@tiptap/core'
import { blockAt, escapeText, fromDoc, joinNote, outline, pmDoc, readProps, section, splitNote, toDoc, writeProp } from './markdown'
import { tagRanges } from './schema'

const OBSIDIAN = `---
tags:
  - ui
  - shop
status: In design
board: "[[Update 3]]"
---
# Shop UI

Shop for the first island. Q&A with R&D: prices go up -> later, and a < b > c.
Some <b>bold html</b> and a snake_case_name, see [[Rebirth flow]] and [[Heroes|the heroes]].

![[shop-reference.png]]

> [!note] Pricing
> Prices are in Robux with the official glyph.

## To do

- [x] Pick the 4 starter items
- [ ] Build the frame
    - [ ] Nested task with 4 spaces

* Star bullet one
* Star bullet two

1. First
2. Second

| Item | Kind | Robux |
|------|------|------:|
| Gold pack | Coins | 49 |
| Speed boost | Pass | 99 |

<div align="center">
<img src="banner.png" width="200">
</div>

The odds follow the table[^1].


[^1]: Checked against the shop reference.

%% hidden comment %%

\`\`\`lua
local x = 1
\`\`\`

Last line with __underscores__ and *stars*, https://example.com/a_b_c
`

const roundTrip = (text: string) => {
  const note = splitNote(text)
  return joinNote(note, fromDoc(toDoc(note.body)))
}

const find = (doc: JSONContent, type: string): JSONContent[] => [...(doc.type === type ? [doc] : []), ...(doc.content ?? []).flatMap((c) => find(c, type))]

const textNode = (doc: JSONContent, starts: string) => find(doc, 'text').find((t) => t.text?.startsWith(starts))!

function editAndSave(text: string, edit: (doc: JSONContent) => void) {
  const note = splitNote(text)
  const doc = toDoc(note.body)
  edit(doc)
  return joinNote(note, fromDoc(doc))
}

function changedLines(before: string, after: string) {
  const a = before.split('\n')
  const b = after.split('\n')
  expect(b).toHaveLength(a.length)
  return a.flatMap((line, i) => (line === b[i] ? [] : [[line, b[i]]]))
}

describe('note markdown', () => {
  test('an Obsidian note comes back byte for byte', () => {
    expect(roundTrip(OBSIDIAN)).toBe(OBSIDIAN)
  })

  test('an edit in one paragraph changes only that line', () => {
    const after = editAndSave(OBSIDIAN, (doc) => {
      const t = textNode(doc, 'The odds')
      t.text = t.text!.replace('odds', 'chances')
    })
    expect(changedLines(OBSIDIAN, after)).toEqual([['The odds follow the table[^1].', 'The chances follow the table[^1].']])
  })

  test('an edit in a paragraph with entities, html and snake_case keeps them as written', () => {
    const after = editAndSave(OBSIDIAN, (doc) => {
      const t = textNode(doc, 'Shop for')
      t.text = t.text!.replace('first', 'second')
    })
    expect(changedLines(OBSIDIAN, after)).toEqual([['Shop for the first island. Q&A with R&D: prices go up -> later, and a < b > c.', 'Shop for the second island. Q&A with R&D: prices go up -> later, and a < b > c.']])
  })

  test('an edit in a star list keeps the star marker', () => {
    const after = editAndSave(OBSIDIAN, (doc) => {
      const t = textNode(doc, 'Star bullet two')
      t.text = 'Star bullet 2'
    })
    expect(changedLines(OBSIDIAN, after)).toEqual([['* Star bullet two', '* Star bullet 2']])
  })

  test('a new block between others is separated by one blank line and empty paragraphs leave no entity', () => {
    const after = editAndSave(OBSIDIAN, (doc) => {
      const at = doc.content!.findIndex((n) => n.type === 'heading' && n.attrs?.level === 2)
      doc.content!.splice(at, 0, { type: 'paragraph', content: [{ type: 'text', text: 'New line' }] }, { type: 'paragraph' })
    })
    expect(after).not.toContain('&nbsp;')
    expect(after).toContain('> Prices are in Robux with the official glyph.\n\nNew line\n\n\n## To do\n')
    expect(after.replace('New line\n\n\n', '')).toBe(OBSIDIAN)
  })

  test('callouts, footnotes, html and comments are kept verbatim as raw blocks', () => {
    const doc = toDoc(splitNote(OBSIDIAN).body)
    expect(find(doc, 'rawBlock').map((n) => n.attrs?.raw)).toEqual([
      '> [!note] Pricing\n> Prices are in Robux with the official glyph.',
      '<div align="center">\n<img src="banner.png" width="200">\n</div>',
      '[^1]: Checked against the shop reference.',
      '%% hidden comment %%',
    ])
  })

  test('wikilinks, tasks and the table are real nodes', () => {
    const doc = toDoc(splitNote(OBSIDIAN).body)
    expect(find(doc, 'wikilink').map((n) => n.attrs?.raw)).toEqual(['[[Rebirth flow]]', '[[Heroes|the heroes]]', '![[shop-reference.png]]'])
    expect(find(doc, 'taskItem').map((n) => n.attrs?.checked)).toEqual([true, false, false])
    expect(find(doc, 'table')).toHaveLength(1)
  })

  test('typed text is escaped only where it would turn into markdown', () => {
    expect(escapeText('Q&A <b> -> snake_case a * b')).toBe('Q&A <b> -> snake_case a * b')
    expect(escapeText('*bold* and _it_ and `code` and [x](y) and ~~s~~')).toBe('\\*bold\\* and \\_it\\_ and \\`code\\` and \\[x](y) and \\~\\~s\\~\\~')
  })

  test('CRLF, no frontmatter and no final newline survive', () => {
    const text = 'Line one\r\n\r\n- [ ] task [[Note]]\r\n\r\n| a | b |\r\n|---|---|\r\n| 1 | 2 |'
    expect(splitNote(text).front).toBe('')
    expect(roundTrip(text)).toBe(text)
  })

  test('a property edit keeps the body exactly as it was', () => {
    const note = splitNote(OBSIDIAN.replace(/\n/g, '\r\n'))
    const edited = { ...note, front: writeProp(note.front, 'status', 'Doing') }
    expect(joinNote(edited, null)).toBe(OBSIDIAN.replace(/\n/g, '\r\n').replace('status: In design', 'status: Doing'))
  })

  test('frontmatter reads as properties and writes back in place', () => {
    const front = splitNote(OBSIDIAN).front
    expect(readProps(front)).toEqual([
      { key: 'tags', value: 'ui, shop', list: true },
      { key: 'status', value: 'In design', list: false },
      { key: 'board', value: '"[[Update 3]]"', list: false },
    ])
    expect(writeProp(front, 'status', 'Doing')).toBe(front.replace('status: In design', 'status: Doing'))
    expect(writeProp(front, 'tags', 'ui, shop, robux')).toBe(front.replace('  - shop\n', '  - shop\n  - robux\n'))
    expect(writeProp(front, 'missing', 'x')).toBe(front)
    expect(writeProp(front, 'status', 'In design')).toBe(front)
  })
})

const CALLOUTS = `---
tags: [economy]
---
Intro with #economy and #update-3.

> [!info] Goal
> The first rebirth lands around minute 20.
>
> - [ ] Players keep pets

> [!warning]- Watch out
> Reset the quest log too.
>> [!tip] Nested
>> Still raw.

Middle paragraph.

>[!NOTE]+ No space
> tight
`

describe('callouts', () => {
  test('notes full of callouts come back byte for byte', () => {
    expect(roundTrip(CALLOUTS)).toBe(CALLOUTS)
    expect(roundTrip(CALLOUTS.replace(/\n/g, '\r\n'))).toBe(CALLOUTS.replace(/\n/g, '\r\n'))
  })

  test('an edited callout is written exactly as typed and nothing else moves', () => {
    const typed = '> [!info] Goal\n> Changed   text  with *odd* spacing\\'
    const after = editAndSave(CALLOUTS, (doc) => {
      find(doc, 'rawBlock')[0].attrs!.raw = typed
    })
    expect(after).toBe(CALLOUTS.replace('> [!info] Goal\n> The first rebirth lands around minute 20.\n>\n> - [ ] Players keep pets', typed))
  })
})

describe('outline', () => {
  test('lists the headings with level, text and position, wikilinks by label', () => {
    const doc = pmDoc(toDoc('# Rebirth\n\nText\n\n### Steps [[Shop UI|the shop]]\n\n## Rewards\n'))
    const items = outline(doc)
    expect(items.map(({ level, text }) => [level, text])).toEqual([[1, 'Rebirth'], [3, 'Steps the shop'], [2, 'Rewards']])
    expect(items.map((h) => doc.nodeAt(h.pos)?.type.name)).toEqual(['heading', 'heading', 'heading'])
  })

  test('is empty without headings', () => {
    expect(outline(pmDoc(toDoc('Just text\n')))).toEqual([])
  })
})

describe('blockAt', () => {
  const body = 'First\n\n## Two\n\n- a\n- b\n- c\n\n\nLast line\n'
  test('maps a body line to the block that holds it', () => {
    const doc = toDoc(body)
    expect([0, 1, 2, 4, 5, 6, 7, 9, 20].map((l) => blockAt(doc, l))).toEqual([0, 0, 1, 2, 2, 2, 2, 3, 3])
  })

  test('works on blocks typed after loading', () => {
    const doc = toDoc(body)
    doc.content!.splice(1, 0, { type: 'paragraph', content: [{ type: 'text', text: 'New' }] })
    expect(blockAt(doc, 2)).toBe(1)
    expect(blockAt(doc, 4)).toBe(2)
  })
})

describe('section', () => {
  const body = '# Economy\n\nIntro\n\n## Multipliers\n\nEach rebirth multiplies coins.\n\n### Detail\n\nDeep.\n\n## Gems ##\n\nNot here.\n'
  test('takes the text under a heading until the next heading of the same or higher level', () => {
    expect(section(body, 'multipliers')).toBe('Each rebirth multiplies coins.\n\n### Detail\n\nDeep.')
    expect(section(body, 'Gems')).toBe('Not here.')
  })

  test('ignores hash lines inside fenced code', () => {
    const fenced = '## Setup\n\n```bash\n# install\nnpm i\n```\n\n~~~\n## not a heading\n~~~\n\nAfter.\n\n## Next\n\nNo.\n'
    expect(section(fenced, 'Setup')).toBe('```bash\n# install\nnpm i\n```\n\n~~~\n## not a heading\n~~~\n\nAfter.')
    expect(section(fenced, 'install')).toBeNull()
    expect(section(fenced, 'not a heading')).toBeNull()
  })

  test('without a heading it is the whole body, and a missing heading is null', () => {
    expect(section(body, '')).toBe(body)
    expect(section(body, 'Nope')).toBeNull()
  })
})

describe('tags', () => {
  test('finds tags after a space, a bracket or the line start, never numbers or mid-word hashes', () => {
    expect(tagRanges('#economy and (#update-3) a#b #12 #ui/shop')).toEqual([
      { from: 0, to: 8, name: 'economy' },
      { from: 14, to: 23, name: 'update-3' },
      { from: 33, to: 41, name: 'ui/shop' },
    ])
  })
})

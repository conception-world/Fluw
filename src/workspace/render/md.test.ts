import { describe, expect, it } from 'vitest'
import { renderMarkdown, toggleTask, type RenderHost } from './md'

const host: RenderHost = {
  image: (t) => (t === 'shop.png' ? 'data:image/png;base64,AA' : null),
  exists: (t) => t === 'Shop UI',
}
const html = (src: string) => renderMarkdown(src, host)

describe('renderMarkdown', () => {
  it('turns task items into checkboxes with their source line', () => {
    const out = html('Title\n\n- [ ] one\n* [x] two\n1. [X] three\n- plain')
    expect(out).toContain('<input type="checkbox" aria-label="Task" data-line="2">')
    expect(out).toContain('<input type="checkbox" aria-label="Task" data-line="3" checked>')
    expect(out).toContain('<input type="checkbox" aria-label="Task" data-line="4" checked>')
    expect(out.match(/<input/g)).toHaveLength(3)
  })

  it('renders tables, strikethrough, headings, quotes and rules', () => {
    const out = html('# H\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n~~gone~~\n\n> quote\n\n---')
    expect(out).toContain('<table>')
    expect(out).toContain('<s>gone</s>')
    expect(out).toContain('<h1>H</h1>')
    expect(out).toContain('<blockquote>')
    expect(out).toContain('<hr>')
  })

  it('colors Luau code and leaves other languages plain', () => {
    const lua = html('```luau\nlocal x = 1 -- hi\n```')
    expect(lua).toContain('<pre class="code" data-lang="luau"><code>')
    expect(lua).toContain('<span class="kw">local</span>')
    expect(lua).toContain('<span class="cm">-- hi</span>')
    expect(html('```js\nlocal x\n```')).not.toContain('<span')
  })

  it('renders callouts with aliases, unknown types and folding', () => {
    const warn = html('> [!warning] Watch out\n> body **bold**')
    expect(warn).toContain('<div class="callout" data-type="warning">')
    expect(warn).toContain('<span>Watch out</span>')
    expect(warn).toContain('<div class="callout-body"><p>body <strong>bold</strong></p>')
    expect(html('> [!tldr]\n> x')).toContain('data-type="abstract"')
    expect(html('> [!weird] T\n> x')).toContain('data-type="note"')
    expect(html('> [!tip]- Closed\n> x')).toContain('data-type="tip" data-fold="closed"')
    expect(html('> [!tip]+ Open\n> x')).toContain('data-fold="open"')
    expect(html('> [!info] Only title')).toContain('<div class="callout-body"></div>')
    expect(html('> plain quote')).toContain('<blockquote>')
  })

  it('renders wikilinks, embeds, tags and highlights', () => {
    const out = html('[[Shop UI]] [[Egg odds|odds]] [[Shop UI#Buy]] ![[shop.png]] ![[gone.png]] ![[Shop UI]] #monetization ==hot==')
    expect(out).toContain('<a data-wikilink="Shop UI" tabindex="0" role="link">Shop UI</a>')
    expect(out).toContain('<a class="missing" data-wikilink="Egg odds" tabindex="0" role="link">odds</a>')
    expect(out).toContain('<a data-wikilink="Shop UI#Buy" tabindex="0" role="link">Shop UI &gt; Buy</a>')
    expect(out).toContain('<img src="data:image/png;base64,AA" alt="shop.png">')
    expect(out).toContain('<a class="missing" data-wikilink="gone.png" tabindex="0" role="link">gone.png</a>')
    expect(out).toContain('<a class="embed" data-wikilink="Shop UI"')
    expect(out).toContain('<span data-tag="monetization">#monetization</span>')
    expect(out).toContain('<mark>hot</mark>')
  })

  it('leaves non-tags, code and headings alone', () => {
    const out = html('# Heading\n\n`#nope` and #123 and a#b and https://x.com/#frag\n\n```\n#code\n```')
    expect(out).not.toContain('data-tag')
    expect(out).toContain('data-href="https://x.com/#frag"')
  })

  it('keeps external links as data-href only', () => {
    expect(html('[site](https://example.com)')).toContain('<a data-href="https://example.com" tabindex="0" role="link">site</a>')
    expect(html('https://example.com')).toContain('data-href="https://example.com"')
  })

  it('marks relative links that do not exist and rejects protocol-relative ones', () => {
    expect(html('[a](Shop%20UI.md)')).toContain('data-wikilink="Shop UI.md"')
    expect(html('[a](Gone.md)')).toContain('class="missing"')
    expect(html('[a](//evil.com/x)')).not.toContain('<a')
  })

  it('renders read-only checkboxes disabled and keeps ==marks inside their span', () => {
    expect(renderMarkdown('- [ ] a', host, { readonly: true })).toContain(' disabled>')
    expect(html('**==a** b==')).not.toContain('<mark>a</strong>')
  })

  it('is safe', () => {
    expect(html('<script>alert(1)</script>')).toContain('&lt;script&gt;')
    expect(html('[x](javascript:alert(1))')).not.toContain('<a')
    expect(html('![](data:image/png;base64,AA)')).not.toContain('<img')
    expect(html('![x](data:text/html,hi)')).not.toContain('<img')
  })

  it('renders a node with checklist, code, table and callout', () => {
    const out = html('# Shop\n\n- [x] grid\n- [ ] receipt\n\n```lua\nprint(1)\n```\n\n| a |\n|---|\n| 1 |\n\n> [!warning] Eggs\n> Show odds #money')
    for (const part of ['<h1>Shop</h1>', 'checked', '<span class="bi">print</span>', '<td>1</td>', 'data-type="warning"', 'data-tag="money"']) expect(out).toContain(part)
  })
})

describe('toggleTask', () => {
  it('flips only the given line', () => {
    expect(toggleTask('a\n- [ ] b\n- [x] c', 1)).toBe('a\n- [x] b\n- [x] c')
    expect(toggleTask('a\n- [ ] b\n- [x] c', 2)).toBe('a\n- [ ] b\n- [ ] c')
    expect(toggleTask('- [X] c', 0)).toBe('- [ ] c')
    expect(toggleTask('1. [ ]  spaced  \n', 0)).toBe('1. [x]  spaced  \n')
  })

  it('keeps CRLF and ignores lines that are not tasks', () => {
    expect(toggleTask('- [ ] a\r\n- [ ] b\r\n', 1)).toBe('- [ ] a\r\n- [x] b\r\n')
    expect(toggleTask('text [ ] here', 0)).toBe('text [ ] here')
    expect(toggleTask('- [x]foo', 0)).toBe('- [x]foo')
    expect(toggleTask('- [ ] a', 5)).toBe('- [ ] a')
  })
})

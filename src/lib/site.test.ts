import { describe, expect, it } from 'vitest'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const DOCS = join(__dirname, '../../docs')
const pages = readdirSync(DOCS).filter((f) => f.endsWith('.html'))
const html = Object.fromEntries(pages.map((f) => [f, readFileSync(join(DOCS, f), 'utf8')]))
const ids = (text: string) => new Set([...text.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]))
const links = (text: string) => [...text.matchAll(/\s(?:href|src)="([^"]+)"/g)].map((m) => m[1]).filter((u) => !/^(https?:|mailto:)/.test(u))
const nav = (text: string) => text.match(/<nav class="side"[\s\S]*?<\/nav>/)?.[0].replace(/ aria-current="page"/g, '')

describe('site', () => {
  it('has the pages the menu lists', () => {
    expect(pages).toContain('index.html')
    expect(pages.length).toBeGreaterThan(5)
  })

  it.each(pages)('%s links only to files and anchors that exist', (page) => {
    for (const link of links(html[page])) {
      const [file, anchor] = link.split('#')
      const target = file || page
      expect(existsSync(join(DOCS, target)), `${page} → ${link}`).toBe(true)
      if (anchor) expect(ids(html[target] ?? '').has(anchor), `${page} → ${link}`).toBe(true)
    }
  })

  it.each(pages)('%s has the same menu as index.html, marking itself', (page) => {
    expect(nav(html[page])).toBe(nav(html['index.html']))
    expect(html[page]).toContain(`href="${page}" aria-current="page"`)
  })

  it.each(pages)('%s gives every image a description and a size', (page) => {
    for (const img of html[page].match(/<img [^>]*>/g) ?? []) {
      if (img.includes('icon.svg')) continue
      expect(img, page).toMatch(/alt="[^"]+"/)
      expect(img, page).toMatch(/width="\d+" height="\d+"/)
    }
  })

  it('uses every screenshot', () => {
    const all = Object.values(html).join('\n')
    const shots = readdirSync(join(DOCS, 'img')).filter((f) => f.endsWith('.png'))
    expect(shots.filter((f) => !all.includes(`img/${f}`))).toEqual([])
  })

  it.each(pages)('%s has no e-mail address or personal folder', (page) => {
    expect(html[page]).not.toMatch(/[\w.+-]+@[\w-]+\.[a-z]{2,}/i)
    expect(html[page]).not.toMatch(/[A-Z]:\\Users\\(?!you\\)/)
  })
})

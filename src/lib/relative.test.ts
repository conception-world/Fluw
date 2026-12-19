import { describe, expect, it } from 'vitest'
import { resolveRelative } from './relative'

describe('resolveRelative', () => {
  it('resolves against the folder', () => {
    expect(resolveRelative('docs', 'a.md')).toBe('docs/a.md')
    expect(resolveRelative('docs/sub', '../img/p.png')).toBe('docs/img/p.png')
    expect(resolveRelative('docs', './a%20b.md#top')).toBe('docs/a b.md')
    expect(resolveRelative('docs', '/src/a.luau')).toBe('src/a.luau')
  })
  it('rejects urls, anchors and escapes', () => {
    expect(resolveRelative('docs', 'https://x.dev')).toBeNull()
    expect(resolveRelative('', '#top')).toBeNull()
    expect(resolveRelative('docs', '../../x')).toBeNull()
  })
})

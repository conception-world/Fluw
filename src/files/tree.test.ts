import { describe, expect, it } from 'vitest'
import { dirsToReload, isInside, parentOf, remap, sortEntries, validName } from './tree.svelte'

const e = (name: string, dir: boolean) => ({ name, path: name, dir })

describe('tree paths', () => {
  it('sorts folders first, then by name ignoring case', () => {
    expect(sortEntries([e('b.lua', false), e('Zed', true), e('A.lua', false), e('alpha', true)]).map((x) => x.name)).toEqual(['alpha', 'Zed', 'A.lua', 'b.lua'])
  })

  it('finds the parent folder', () => {
    expect(parentOf('src/a/b.luau')).toBe('src/a')
    expect(parentOf('README.md')).toBe('')
  })

  it('does not treat a sibling with the same prefix as inside', () => {
    expect(isInside('src/a.luau', 'src')).toBe(true)
    expect(isInside('src2/a.luau', 'src')).toBe(false)
  })

  it('picks the open folders to reload for a batch', () => {
    expect(dirsToReload(['src/a/x.luau', 'src/y.luau', 'other/z'], ['src', 'src/a'])).toEqual(['src', 'src/a'])
    expect(dirsToReload(['top.md'], [])).toEqual([''])
    expect(dirsToReload(['closed/deep/f'], ['src'])).toEqual([])
  })

  it('reloads everything on an empty batch', () => {
    expect(dirsToReload([], ['src/a', 'src'])).toEqual(['', 'src', 'src/a'])
  })

  it('maps tab paths after a move', () => {
    expect(remap('src/a/b.luau', 'src/a', 'lib/a')).toBe('lib/a/b.luau')
    expect(remap('src/a', 'src/a', 'src/c')).toBe('src/c')
    expect(remap('src/ab/b.luau', 'src/a', 'lib/a')).toBe('src/ab/b.luau')
  })

  it('validates names', () => {
    expect(validName(' ok.luau ')).toBe(true)
    for (const bad of ['', '  ', '..', 'a/b', 'a:b', 'a*']) expect(validName(bad)).toBe(false)
  })
})

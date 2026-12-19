import { describe, expect, it } from 'vitest'
import { projectPath, spaceKey, diffKey, isLiveDiff, parseDiffKey, isMarkdown, isModelFile, showsReadOnly, tabKey, tabKind, tabLabel, tabSource } from './tabs'

describe('tab keys', () => {
  it('tells kinds apart and round-trips', () => {
    const key = tabKey('preview', 'docs/a.md')
    expect(key).toBe('preview:docs/a.md')
    expect(tabKind(key)).toBe('preview')
    expect(tabSource(key)).toBe('docs/a.md')
    expect(tabKind('docs/a.md')).toBe('text')
    expect(tabSource('docs/a.md')).toBe('docs/a.md')
  })
  it('labels', () => {
    expect(tabLabel('preview:docs/a.md')).toBe('Preview a.md')
    expect(tabLabel('src/a.luau')).toBe('a.luau')
  })
  it('detects markdown', () => {
    expect(isMarkdown('README.MD')).toBe(true)
    expect(isMarkdown('a.luau')).toBe(false)
  })
  it('model tabs', () => {
    expect(tabKind(tabKey('model', 'a/pet.glb'))).toBe('model')
    expect(tabLabel('model:a/pet.glb')).toBe('pet.glb')
    expect(isModelFile('x.FBX')).toBe(true)
    expect(isModelFile('x.png')).toBe(false)
  })
  it('diff keys', () => {
    expect(diffKey('working', 'src/a.luau')).toBe('diff:working:src/a.luau')
    expect(parseDiffKey('diff:staged:a:b.txt')).toEqual({ scope: 'staged', path: 'a:b.txt' })
    expect(parseDiffKey('diff:abc1234:src/a.luau')).toEqual({ scope: 'abc1234', path: 'src/a.luau' })
    expect(parseDiffKey('diff:working:')).toBeNull()
    expect(parseDiffKey('src/a.luau')).toBeNull()
    expect(tabKind('diff:working:a.luau')).toBe('diff')
    expect(tabSource('diff:staged:src/a.luau')).toBe('src/a.luau')
    expect(tabLabel('diff:working:src/a.luau')).toBe('a.luau (Working tree)')
    expect(tabLabel('diff:staged:src/a.luau')).toBe('a.luau (Staged)')
    expect(isLiveDiff('diff:staged:a')).toBe(true)
    expect(isLiveDiff('diff:abc1234:a')).toBe(false)
  })
  it('routes workspace files by folder', () => {
    const root = 'D:\\Games\\Obby'
    expect(spaceKey('Workspace/Notes/Shop UI.md', root)).toBe('note:D:/Games/Obby/Workspace/Notes/Shop UI.md')
    expect(spaceKey('Workspace/Vault/Lore/Islands.md', root)).toBe('note:D:/Games/Obby/Workspace/Vault/Lore/Islands.md')
    expect(spaceKey('D:/games/Obby/Workspace/Kanban/Update 3.md', root)).toBe('board:D:/Games/Obby/Workspace/Kanban/Update 3.md')
    expect(spaceKey('Workspace/Canvas/Shop flow.canvas', root)).toBe('canvas:D:/Games/Obby/Workspace/Canvas/Shop flow.canvas')
    expect(spaceKey('Workspace/Vault/References/shop.png', root)).toBeNull()
    expect(spaceKey('Workspace/Other/a.md', root)).toBeNull()
    expect(spaceKey('docs/a.md', root)).toBeNull()
    expect(spaceKey('README.md', root)).toBeNull()
    expect(spaceKey('E:/Other/Workspace/Notes/a.md', root)).toBeNull()
    expect(spaceKey('Workspace/Notes/a.md', '')).toBeNull()
  })
  it('workspace tab kinds, labels and project paths', () => {
    const key = 'note:D:/Games/Obby/Workspace/Notes/Shop UI.md'
    expect(tabKind(key)).toBe('note')
    expect(tabSource(key)).toBe('D:/Games/Obby/Workspace/Notes/Shop UI.md')
    expect(tabLabel(key)).toBe('Shop UI')
    expect(tabLabel('canvas:D:/p/Workspace/Canvas/Flow.canvas')).toBe('Flow')
    expect(projectPath(key, 'D:\\Games\\Obby')).toBe('Workspace/Notes/Shop UI.md')
    expect(projectPath('src/a.luau', 'D:/Games/Obby')).toBe('src/a.luau')
  })
})

describe('showsReadOnly', () => {
  it('shows the read-only banner only on tabs that can be edited', () => {
    expect(['a.luau', 'preview:a.md', 'note:N.md', 'board:B.md', 'canvas:C.canvas'].map(showsReadOnly)).toEqual([true, true, true, true, true])
    expect(['diff:working:a.luau', 'model:m.fbx'].map(showsReadOnly)).toEqual([false, false])
  })
})

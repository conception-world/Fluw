import { describe, expect, it } from 'vitest'
import { MAX_GROUPS, dropRight, closeAll, closeOthers, closeTab, dropPath, moveTab, newGroups, openIn, pathsOf, restore, resize, serialize, splitRight, openRight, unreferenced, activePath } from './groups'

const sample = () => {
  const s = newGroups()
  for (const p of ['a', 'b', 'c']) openIn(s, p)
  return s
}

describe('openIn', () => {
  it('creates the first group and activates the path', () => {
    const s = sample()
    expect(s.groups).toHaveLength(1)
    expect(s.groups[0].tabs).toEqual(['a', 'b', 'c'])
    expect(activePath(s)).toBe('c')
  })
  it('focuses the group that already holds the path', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'a')
    openIn(s, 'b')
    expect(s.activeGroup).toBe(s.groups[0].id)
    openIn(s, 'a')
    expect(s.groups[0].active).toBe('a')
    expect(s.groups[0].tabs).toEqual(['a', 'b', 'c'])
  })
})

describe('closing', () => {
  it('closes others and keeps the chosen tab active', () => {
    const s = sample()
    closeOthers(s, s.groups[0].id, 'b')
    expect(s.groups[0].tabs).toEqual(['b'])
    expect(activePath(s)).toBe('b')
  })
  it('closes all', () => {
    const s = sample()
    closeAll(s)
    expect(s.groups).toEqual([])
    expect(pathsOf(s)).toEqual([])
  })
  it('activates a neighbour when the active tab closes', () => {
    const s = sample()
    closeTab(s, s.groups[0].id, 'c')
    expect(s.groups[0].active).toBe('b')
  })
  it('removes an emptied group and gives its width to a neighbour', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'c', true)!
    expect(s.groups).toHaveLength(2)
    closeTab(s, second, 'c')
    expect(s.groups).toHaveLength(1)
    expect(s.widths).toEqual([1])
    expect(s.activeGroup).toBe(s.groups[0].id)
  })
  it('dropPath removes the path from every group', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'a')
    dropPath(s, 'a')
    expect(pathsOf(s)).toEqual(['b', 'c'])
  })
  it('lists the paths no other group keeps open', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'a')!
    const first = s.groups[0].id
    expect(unreferenced(s, [{ id: first, path: 'a' }])).toEqual([])
    expect(unreferenced(s, [{ id: first, path: 'b' }])).toEqual(['b'])
    expect(unreferenced(s, [{ id: first, path: 'a' }, { id: second, path: 'a' }])).toEqual(['a'])
  })
})

describe('moveTab', () => {
  it('moves a tab to another group', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'c')!
    moveTab(s, 'b', s.groups[0].id, second)
    expect(s.groups[0].tabs).toEqual(['a', 'c'])
    expect(s.groups[1].tabs).toEqual(['c', 'b'])
    expect(s.activeGroup).toBe(second)
  })
  it('does not duplicate a path already in the target', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'c')!
    moveTab(s, 'c', s.groups[0].id, second)
    expect(s.groups[1].tabs).toEqual(['c'])
    expect(s.groups[0].tabs).toEqual(['a', 'b'])
  })
  it('removes the source group when its last tab leaves', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'c', true)!
    s.groups[0].tabs = ['a']
    moveTab(s, 'a', s.groups[0].id, second)
    expect(s.groups).toHaveLength(1)
    expect(s.groups[0].tabs).toEqual(['c', 'a'])
  })
  it('reorders inside a group', () => {
    const s = sample()
    moveTab(s, 'a', s.groups[0].id, s.groups[0].id, 3)
    expect(s.groups[0].tabs).toEqual(['b', 'c', 'a'])
    moveTab(s, 'a', s.groups[0].id, s.groups[0].id, 0)
    expect(s.groups[0].tabs).toEqual(['a', 'b', 'c'])
  })
})

describe('splitRight', () => {
  it('stops at the group limit', () => {
    const s = sample()
    for (let i = 0; i < MAX_GROUPS + 2; i++) splitRight(s, s.groups[s.groups.length - 1].id, 'c')
    expect(s.groups).toHaveLength(MAX_GROUPS)
    expect(splitRight(s, s.groups[0].id, 'a')).toBeNull()
    expect(s.widths.reduce((a, b) => a + b, 0)).toBeCloseTo(1)
  })
  it('halves the width of the source', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'c')
    expect(s.widths).toEqual([0.5, 0.5])
  })
})

describe('splitRight from another group', () => {
  it('moves a path from a different source group', () => {
    const s = sample()
    const second = splitRight(s, s.groups[0].id, 'c')!
    const third = splitRight(s, second, 'c', true, s.groups[0].id)!
    expect(s.groups.map((g) => g.tabs)).toEqual([['a', 'b'], ['c'], ['c']])
    expect(s.activeGroup).toBe(third)
  })
})

describe('dropRight', () => {
  it('moves the tab into a new group on the right', () => {
    const s = sample()
    const id = dropRight(s, 'a', s.groups[0].id, s.groups[0].id)!
    expect(s.groups.map((g) => g.tabs)).toEqual([['b', 'c'], ['a']])
    expect(s.activeGroup).toBe(id)
  })
  it('refuses past the limit', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'a')
    splitRight(s, s.groups[0].id, 'b')
    expect(dropRight(s, 'c', s.groups[0].id, s.groups[0].id)).toBeNull()
  })
})

describe('resize', () => {
  it('moves a boundary within the minimum', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'c')
    resize(s, 0, 0.7)
    expect(s.widths[0]).toBeCloseTo(0.7)
    expect(s.widths[1]).toBeCloseTo(0.3)
    resize(s, 0, 0.99)
    expect(s.widths[1]).toBeCloseTo(0.15)
  })
  it('keeps a pixel minimum when given one', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'c')
    resize(s, 0, 0.99, 220 / 600)
    expect(s.widths[1]).toBeCloseTo(220 / 600)
    resize(s, 0, 0.1, 220 / 600)
    expect(s.widths[0]).toBeCloseTo(220 / 600)
  })
})

describe('restore', () => {
  it('skips missing files and drops emptied groups', () => {
    const stored = { groups: [{ tabs: ['a', 'gone'], active: 'gone' }, { tabs: ['gone2'], active: null }, { tabs: ['c'], active: 'c' }], activeGroup: 2, widths: [0.5, 0.2, 0.3] }
    const s = restore(stored, (p) => p !== 'gone' && p !== 'gone2')
    expect(s.groups.map((g) => g.tabs)).toEqual([['a'], ['c']])
    expect(s.groups[0].active).toBe('a')
    expect(s.activeGroup).toBe(s.groups[1].id)
    expect(s.widths.reduce((a, b) => a + b, 0)).toBeCloseTo(1)
  })
  it('survives garbage and caps the group count', () => {
    expect(restore(null, () => true).groups).toEqual([])
    expect(restore({ groups: 5 }, () => true).groups).toEqual([])
    const many = { groups: Array.from({ length: 6 }, (_, i) => ({ tabs: [`f${i}`], active: null })), widths: [] }
    expect(restore(many, () => true).groups).toHaveLength(MAX_GROUPS)
  })
  it('round-trips through serialize', () => {
    const s = sample()
    splitRight(s, s.groups[0].id, 'b')
    const again = restore(JSON.parse(JSON.stringify(serialize(s))), () => true)
    expect(serialize(again)).toEqual(serialize(s))
  })
})

describe('openRight', () => {
  it('creates a group to the right and keeps the source tab active', () => {
    const s = sample()
    const id = openRight(s, s.groups[0].id, 'preview:x')
    expect(s.groups.map((g) => g.tabs)).toEqual([['a', 'b', 'c'], ['preview:x']])
    expect(s.activeGroup).toBe(id)
    expect(s.groups[0].active).toBe('c')
  })
  it('reuses the next group, and an existing holder', () => {
    const s = sample()
    openRight(s, s.groups[0].id, 'preview:x')
    openRight(s, s.groups[0].id, 'preview:y')
    expect(s.groups[1].tabs).toEqual(['preview:x', 'preview:y'])
    expect(openRight(s, s.groups[0].id, 'preview:x')).toBe(s.groups[1].id)
    expect(s.groups[1].active).toBe('preview:x')
  })
  it('falls back to the same group at the limit', () => {
    const s = sample()
    openRight(s, s.groups[0].id, 'p1')
    openRight(s, s.groups[1].id, 'p2')
    const last = s.groups[2].id
    expect(openRight(s, last, 'p3')).toBe(last)
    expect(s.groups).toHaveLength(MAX_GROUPS)
  })
})

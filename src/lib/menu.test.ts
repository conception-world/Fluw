import { describe, expect, it } from 'vitest'
import { hasChecks, place, step, type MenuItem } from './menu'

const run = () => {}
const items: MenuItem[] = [
  { label: 'A', run },
  { separator: true },
  { label: 'B', run, disabled: true },
  { label: 'C', run },
]

describe('step', () => {
  it('skips separators and disabled items', () => {
    expect(step(items, 0, 1)).toBe(3)
  })
  it('wraps around both ways', () => {
    expect(step(items, 3, 1)).toBe(0)
    expect(step(items, 0, -1)).toBe(3)
  })
  it('starts at the first usable item from -1', () => {
    expect(step(items, -1, 1)).toBe(0)
  })
  it('returns -1 when nothing is usable', () => {
    expect(step([{ separator: true }], -1, 1)).toBe(-1)
  })
})

describe('place', () => {
  it('keeps the menu where it was opened when it fits', () => {
    expect(place(100, 100, 200, 120, 1000, 800)).toEqual({ x: 100, y: 100 })
  })
  it('opens upward when the bottom would overflow', () => {
    expect(place(100, 750, 200, 120, 1000, 800)).toEqual({ x: 100, y: 630 })
  })
  it('opens upward above the anchor instead of over it', () => {
    expect(place(100, 754, 200, 120, 1000, 800, 8, 'start', 36)).toEqual({ x: 100, y: 598 })
    expect(place(100, 100, 200, 120, 1000, 800, 8, 'start', 36)).toEqual({ x: 100, y: 100 })
  })
  it('pulls back from the right edge', () => {
    expect(place(950, 100, 200, 120, 1000, 800)).toEqual({ x: 792, y: 100 })
  })
  it('ends at x when aligned to the end, staying inside the left edge', () => {
    expect(place(600, 100, 200, 120, 1000, 800, 8, 'end')).toEqual({ x: 400, y: 100 })
    expect(place(100, 100, 200, 120, 1000, 800, 8, 'end')).toEqual({ x: 8, y: 100 })
  })
})

describe('hasChecks', () => {
  it('is true only when some item defines checked', () => {
    expect(hasChecks(items)).toBe(false)
    expect(hasChecks([...items, { label: 'D', run, checked: false }])).toBe(true)
  })
})

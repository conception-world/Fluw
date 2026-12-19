import { describe, expect, it } from 'vitest'
import { anchor, arrowPath, clampScale, nearestSide, resize, sides, toWorld, zoomAt } from './geometry'

describe('zoom', () => {
  it('clamps between 25% and 200%', () => {
    expect(clampScale(0.1)).toBe(0.25)
    expect(clampScale(3)).toBe(2)
    expect(clampScale(1.004)).toBe(1.004)
  })

  it('keeps the point under the cursor in place', () => {
    const view = { x: 40, y: 56, scale: 1 }
    const cursor = { x: 300, y: 200 }
    const before = toWorld(view, cursor)
    const next = zoomAt(view, 1.5, cursor)
    expect(next.scale).toBe(1.5)
    const after = toWorld(next, cursor)
    expect(after.x).toBeCloseTo(before.x)
    expect(after.y).toBeCloseTo(before.y)
  })

  it('stops at the limit without drifting', () => {
    const view = { x: 0, y: 0, scale: 2 }
    expect(zoomAt(view, 4, { x: 100, y: 100 })).toEqual({ x: 0, y: 0, scale: 2 })
  })
})

describe('edge snapping', () => {
  const a = { x: 0, y: 0, width: 200, height: 100 }

  it('joins facing sides', () => {
    expect(sides(a, { x: 400, y: 20, width: 100, height: 100 })).toEqual(['right', 'left'])
    expect(sides(a, { x: -400, y: 0, width: 100, height: 100 })).toEqual(['left', 'right'])
    expect(sides(a, { x: 0, y: 300, width: 200, height: 100 })).toEqual(['bottom', 'top'])
    expect(sides(a, { x: 20, y: -300, width: 200, height: 100 })).toEqual(['top', 'bottom'])
  })

  it('weighs the gap by size so wide nodes stacked vertically link top to bottom', () => {
    expect(sides({ x: 0, y: 0, width: 600, height: 60 }, { x: 150, y: 120, width: 600, height: 60 })).toEqual(['bottom', 'top'])
  })

  it('anchors at the middle of the side and points the arrow into the node', () => {
    expect(anchor(a, 'left')).toEqual({ x: 0, y: 50 })
    expect(anchor(a, 'bottom')).toEqual({ x: 100, y: 100 })
    expect(arrowPath({ x: 0, y: 50 }, 'left', 8)).toBe('M-8 46 L0 50 L-8 54')
  })

  it('finds the nearest side to a point', () => {
    expect(nearestSide(a, { x: 195, y: 50 })).toBe('right')
    expect(nearestSide(a, { x: 100, y: 2 })).toBe('top')
  })
})

describe('resize', () => {
  it('moves the opposite corner and keeps a minimum size', () => {
    const box = { x: 0, y: 0, width: 200, height: 100 }
    expect(resize(box, 'se', 50, 20)).toEqual({ x: 0, y: 0, width: 250, height: 120 })
    expect(resize(box, 'nw', 50, 20)).toEqual({ x: 50, y: 20, width: 150, height: 80 })
    expect(resize(box, 'nw', 500, 500)).toEqual({ x: 160, y: 60, width: 40, height: 40 })
  })
})

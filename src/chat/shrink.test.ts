import { describe, expect, it } from 'vitest'
import { fitSide, jpegName } from './shrink'

describe('shrink', () => {
  it('fits the longer side and keeps the shape', () => {
    expect(fitSide(4000, 3000)).toEqual({ width: 1568, height: 1176 })
    expect(fitSide(1000, 5000)).toEqual({ width: 314, height: 1568 })
    expect(fitSide(800, 600)).toEqual({ width: 800, height: 600 })
  })

  it('renames to jpg', () => {
    expect(jpegName('image.png')).toBe('image.jpg')
    expect(jpegName('shot')).toBe('shot.jpg')
    expect(jpegName('a.b.webp')).toBe('a.b.jpg')
  })
})

import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { contrast } from './contrast'

const css = readFileSync('src/styles/tokens.css', 'utf8')
const token = (name: string) => {
  const hit = css.match(new RegExp(`--${name}:\\s*(#[0-9a-fA-F]{6})`))
  if (!hit) throw new Error(`token --${name} not found`)
  return hit[1]
}

describe('tokens', () => {
  it('main and secondary text read on every surface', () => {
    for (const surface of ['surface', 'raised']) {
      expect(contrast(token('t1'), token(surface))).toBeGreaterThanOrEqual(4.5)
      expect(contrast(token('t2'), token(surface))).toBeGreaterThanOrEqual(4.5)
    }
  })

  it('muted text reads on the panel surface', () => {
    expect(contrast(token('t3'), token('surface'))).toBeGreaterThanOrEqual(4.5)
  })

  it('white text reads on the accent and accent text reads on the surface', () => {
    expect(contrast('#ffffff', token('acc'))).toBeGreaterThanOrEqual(4.5)
    expect(contrast(token('acc-t'), token('surface'))).toBeGreaterThanOrEqual(4.5)
  })

  it('contrast is symmetric and 21 for black on white', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 1)
    expect(contrast('#ffffff', '#000000')).toBeCloseTo(21, 1)
  })
})

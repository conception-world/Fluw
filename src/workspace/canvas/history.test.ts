import { describe, expect, it } from 'vitest'
import { History } from './history'

describe('history', () => {
  it('undoes and redoes in order', () => {
    const h = new History<string>()
    h.push('a')
    h.push('b')
    expect(h.undo('c')).toBe('b')
    expect(h.undo('b')).toBe('a')
    expect(h.undo('a')).toBeUndefined()
    expect(h.redo('a')).toBe('b')
    expect(h.redo('b')).toBe('c')
    expect(h.redo('c')).toBeUndefined()
  })

  it('keeps the last 50 steps', () => {
    const h = new History<number>(50)
    for (let i = 0; i < 60; i++) h.push(i)
    let state = 60
    let steps = 0
    for (let prev = h.undo(state); prev !== undefined; prev = h.undo(state)) {
      state = prev
      steps++
    }
    expect(steps).toBe(50)
    expect(state).toBe(10)
  })

  it('drops redo after a new change and on clear', () => {
    const h = new History<string>()
    h.push('a')
    h.undo('b')
    h.push('x')
    expect(h.redo('y')).toBeUndefined()
    h.clear()
    expect(h.undo('y')).toBeUndefined()
  })
})

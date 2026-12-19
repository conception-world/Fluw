import { describe, expect, test } from 'vitest'
import { beforeWrite, onDisk } from './sync'

const base = { saved: 'a', written: null, buffer: 'a', busy: false }

describe('note disk sync', () => {
  test('an outside change reloads a clean note', () => {
    expect(onDisk({ ...base, disk: 'agent' })).toBe('reload')
  })

  test('an outside change during an edit or a pending save opens the conflict bar', () => {
    expect(onDisk({ ...base, buffer: 'a mine', busy: true, disk: 'agent' })).toBe('conflict')
    expect(onDisk({ ...base, busy: true, disk: 'agent' })).toBe('conflict')
  })

  test('the echo of our own save is ignored, even after more typing', () => {
    expect(onDisk({ ...base, written: 'a mine', buffer: 'a mine', busy: true, disk: 'a mine' })).toBe('ignore')
    expect(onDisk({ ...base, written: 'a mine', buffer: 'a mine more', busy: true, disk: 'a mine' })).toBe('ignore')
    expect(onDisk({ ...base, saved: 'a mine', written: 'a mine', buffer: 'a mine', disk: 'a mine' })).toBe('ignore')
  })

  test('a change that matches the buffer is adopted and a missing file is ignored', () => {
    expect(onDisk({ ...base, buffer: 'same', busy: true, disk: 'same' })).toBe('adopt')
    expect(onDisk({ ...base, disk: null })).toBe('ignore')
  })

  test('a save never overwrites a change it has not seen', () => {
    expect(beforeWrite({ disk: 'a', saved: 'a', text: 'b' })).toBe('write')
    expect(beforeWrite({ disk: null, saved: 'a', text: 'b' })).toBe('write')
    expect(beforeWrite({ disk: 'agent', saved: 'a', text: 'b' })).toBe('conflict')
    expect(beforeWrite({ disk: 'b', saved: 'a', text: 'b' })).toBe('skip')
  })

  test('closing a note that was renamed or trashed does not bring the old file back', () => {
    expect(beforeWrite({ disk: null, saved: 'a', text: 'b', closing: true })).toBe('gone')
    expect(beforeWrite({ disk: 'a', saved: 'a', text: 'b', closing: true })).toBe('write')
  })
})

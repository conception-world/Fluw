import { describe, expect, it } from 'vitest'
import { access, isReadOnlyError, writeFailure } from './access.svelte'

describe('access', () => {
  it('flips to read-only on a permission error and keeps other errors as they are', async () => {
    expect(await writeFailure('disk full')).toBe('disk full')
    expect(access.readOnly).toBe(false)
    expect(isReadOnlyError(new Error('fluw:read-only'))).toBe(true)
    expect(await writeFailure('fluw:read-only')).toMatch(/read-only/)
    expect(access.readOnly).toBe(true)
  })
})

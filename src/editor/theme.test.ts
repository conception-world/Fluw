import { afterEach, describe, expect, it, vi } from 'vitest'
import { fluwTheme } from './theme'

function stubTokens(tokens: Record<string, string>) {
  vi.stubGlobal('document', { documentElement: {} })
  vi.stubGlobal('getComputedStyle', () => ({ getPropertyValue: (name: string) => tokens[name] ?? '#000000' }))
}

describe('fluwTheme', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('keeps the line highlight neutral when the build shortens a token to three digits', () => {
    stubTokens({ '--fill': '#333', '--acc': '#2f5fd8' })
    const { colors } = fluwTheme()
    expect(colors['editor.lineHighlightBackground']).toBe('#33333366')
    expect(colors['editor.selectionBackground']).toBe('#2f5fd866')
  })
})

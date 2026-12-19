import { describe, expect, it } from 'vitest'
import { scriptIndex } from './output'
import { errorsAfter, fixText, same, scriptPaths } from './playtest'

const TREE = { name: 'game', children: [{ name: 'ServerScriptService', children: [{ name: 'Pets', filePaths: ['src/Pets.luau'] }] }] }

const OUT = [
  'old line',
  "ServerScriptService.Pets:1: old error",
  'Fluw Test abc',
  'Player1 joined',
  "ServerScriptService.Pets:11: attempt to index nil",
  'Stack Begin',
  "Script 'ServerScriptService.Pets', Line 11",
  'Stack End',
  'tick',
  "ServerScriptService.Pets:11: attempt to index nil",
  'Stack Begin',
  "Script 'ServerScriptService.Pets', Line 11",
  'Stack End',
].join('\n')

describe('errorsAfter', () => {
  it('cuts at the nonce and merges repeats', () => {
    const errors = errorsAfter(OUT, 'Fluw Test abc', scriptIndex(TREE))
    expect(errors).toHaveLength(1)
    expect(errors[0]).toMatchObject({ message: 'ServerScriptService.Pets:11: attempt to index nil', file: 'src/Pets.luau', line: 11 })
  })

  it('falls back to the saved size when the nonce is missing', () => {
    const errors = errorsAfter(OUT, 'nope', null, 3)
    expect(errors).toHaveLength(1)
    expect(errors[0].file).toBeNull()
    expect(errorsAfter(OUT, 'nope', null, 0)).toHaveLength(2)
  })

  it('finds nothing in a clean run', () => {
    expect(errorsAfter('a\nFluw Test abc\nhello', 'Fluw Test abc')).toEqual([])
  })
})

describe('helpers', () => {
  it('maps script files to Studio paths', () => {
    expect(scriptPaths(TREE).get('src/Pets.luau')).toEqual(['ServerScriptService', 'Pets'])
  })

  it('compares sources ignoring carriage returns', () => {
    expect(same('a\r\nb', 'a\nb')).toBe(true)
    expect(same(null, null)).toBe(true)
    expect(same(null, 'a')).toBe(false)
  })

  it('builds the message for the agent', () => {
    const text = fixText([{ message: 'm', raw: 'raw one', file: null, line: null }])
    expect(text.startsWith('The Studio test found these errors. Fix them.\n\n```text\nraw one\n```')).toBe(true)
  })
})

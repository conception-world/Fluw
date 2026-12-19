import { describe, expect, it } from 'vitest'
import { MAX_ROWS, fixText, frameOf, mainSpot, parseOutput, scriptIndex, type ErrorEntry, type SourceNode } from './output'

const map: SourceNode = {
  name: 'Game',
  children: [
    { name: 'ServerScriptService', children: [{ name: 'Foo', children: [{ name: 'Bar', filePaths: ['src/server/Foo/Bar.server.luau'] }] }] },
    { name: 'StarterPlayer', children: [{ name: 'StarterPlayerScripts', children: [{ name: 'Hello', filePaths: ['src\\client\\Hello.client.luau', 'x.json'] }] }] },
    { name: 'StarterGui', children: [{ name: 'Hud', filePaths: ['src/ui/Hud.luau'] }] },
    { name: 'ReplicatedStorage', children: [{ name: 'Packages', children: [{ name: 'Promise', filePaths: ['Packages/Promise.luau'] }] }] },
  ],
}
const index = scriptIndex(map)

const errors = (rows: ReturnType<typeof parseOutput>) => rows.filter((r): r is ErrorEntry => r.kind === 'error')

describe('parseOutput', () => {
  it('reads a plain head as an error with one frame', () => {
    const rows = parseOutput("print line\nServerScriptService.Foo.Bar:12: boom\nnext", index)
    expect(rows.map((r) => r.kind)).toEqual(['line', 'error', 'line'])
    const [e] = errors(rows)
    expect(e.message).toBe('ServerScriptService.Foo.Bar:12: boom')
    expect(e.raw).toBe('ServerScriptService.Foo.Bar:12: boom')
    expect(e.frames).toEqual([{ path: 'ServerScriptService.Foo.Bar', file: 'src/server/Foo/Bar.server.luau', line: 12, inProject: true, package: false }])
    expect(e.count).toBe(1)
  })

  it('reads a Stack Begin block into frames, head first', () => {
    const text = [
      "Players.P1.PlayerScripts.Hello:4: attempt to index nil",
      'Stack Begin',
      "Script 'Players.P1.PlayerScripts.Hello', Line 4",
      "Script 'ReplicatedStorage.Packages.Promise', Line 9",
      'Stack End',
      'after',
    ].join('\r\n')
    const rows = parseOutput(text, index)
    expect(rows).toHaveLength(2)
    const [e] = errors(rows)
    expect(e.raw.split('\n')).toHaveLength(5)
    expect(e.frames.map((f) => [f.file, f.line, f.package])).toEqual([
      ['src/client/Hello.client.luau', 4, false],
      ['Packages/Promise.luau', 9, true],
    ])
  })

  it('keeps the head frame when the stack starts elsewhere', () => {
    const text = "A.B:1: x\nStack Begin\nScript 'C.D', Line 7\nStack End"
    expect(errors(parseOutput(text, null))[0].frames.map((f) => [f.path, f.line])).toEqual([['A.B', 1], ['C.D', 7]])
  })

  it('turns a headless line followed by a stack into an error', () => {
    const [e] = errors(parseOutput("Something broke\nStack Begin\nScript 'ServerScriptService.Foo.Bar', Line 3\nStack End", index))
    expect(e.message).toBe('Something broke')
    expect(e.frames[0].file).toBe('src/server/Foo/Bar.server.luau')
  })

  it('merges equal errors in a row into one with a count', () => {
    const one = "ServerScriptService.Foo.Bar:12: boom\nStack Begin\nScript 'ServerScriptService.Foo.Bar', Line 12\nStack End"
    const rows = parseOutput([one, one, one, 'other', one].join('\n'), index)
    expect(errors(rows).map((e) => e.count)).toEqual([3, 1])
  })

  it('leaves Infinite yield as plain lines', () => {
    const text = "Infinite yield possible on 'X:WaitForChild(\"Y\")'\nStack Begin\nScript 'A.B', Line 2\nStack End"
    const rows = parseOutput(text, index)
    expect(rows.every((r) => r.kind === 'line')).toBe(true)
    expect(rows).toHaveLength(4)
    expect(rows[0]).toMatchObject({ warn: true })
    expect(rows[1]).toMatchObject({ warn: false })
  })

  it('keeps at most 2000 rows, the latest ones', () => {
    const text = Array.from({ length: MAX_ROWS + 50 }, (_, i) => `line ${i}`).join('\n')
    const rows = parseOutput(text)
    expect(rows).toHaveLength(MAX_ROWS)
    expect(rows[0]).toMatchObject({ text: 'line 50' })
    expect(rows.at(-1)).toMatchObject({ text: `line ${MAX_ROWS + 49}` })
  })
})

describe('scriptIndex and frameOf', () => {
  it('maps instance paths to the first Luau file with forward slashes', () => {
    expect(index.get('StarterPlayer.StarterPlayerScripts.Hello')).toBe('src/client/Hello.client.luau')
    expect(index.get('ServerScriptService.Foo.Bar')).toBe('src/server/Foo/Bar.server.luau')
  })

  it('resolves the Play copies through the aliases and strips game.', () => {
    expect(frameOf('Players.Ana.PlayerScripts.Hello', 2, index).file).toBe('src/client/Hello.client.luau')
    expect(frameOf('Players.Ana.PlayerGui.Hud', 2, index).file).toBe('src/ui/Hud.luau')
    expect(frameOf('game.ServerScriptService.Foo.Bar', 2, index).file).toBe('src/server/Foo/Bar.server.luau')
    expect(frameOf('Workspace.Lixo.Script', 1, index)).toMatchObject({ file: null, inProject: false })
    expect(frameOf('ServerScriptService.Foo.Bar', 1, null).inProject).toBe(false)
  })

  it('flags package files', () => {
    expect(frameOf('ReplicatedStorage.Packages.Promise', 1, index)).toMatchObject({ inProject: true, package: true })
  })
})

describe('mainSpot and fixText', () => {
  const entry = (frames: ReturnType<typeof frameOf>[]): ErrorEntry => ({ kind: 'error', message: 'm', raw: 'm', frames, count: 1 })

  it('skips packages and frames outside the project', () => {
    const e = entry([frameOf('Workspace.Lixo.Script', 1, index), frameOf('ReplicatedStorage.Packages.Promise', 9, index), frameOf('ServerScriptService.Foo.Bar', 12, index)])
    expect(mainSpot(e)?.file).toBe('src/server/Foo/Bar.server.luau')
    expect(mainSpot(entry([frameOf('Workspace.Lixo.Script', 1, index)]))).toBeNull()
    expect(mainSpot(entry([]))).toBeNull()
  })

  it('writes the prompt with the raw error and the frame list in one block', () => {
    const e = entry([frameOf('ServerScriptService.Foo.Bar', 12, index), frameOf('Workspace.Lixo.Script', 1, index)])
    expect(fixText({ ...e, raw: 'A.B:1: x' })).toBe(
      'Fix this error.\n\n```text\nA.B:1: x\n\nFrames:\n- src/server/Foo/Bar.server.luau:12\n- Workspace.Lixo.Script:1 (not in the project)\n```',
    )
  })
})

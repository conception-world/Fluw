import { expect, test } from 'vitest'
import {
  relFromUri, syncKindOf, toFileUri, toCompletion, toHover, toLspChange, toLspPosition, toMarker, toRange,
} from './convert'

const range = { start: { line: 2, character: 4 }, end: { line: 2, character: 9 } }
const monacoRange = { startLineNumber: 3, startColumn: 5, endLineNumber: 3, endColumn: 10 }

test('posições e ranges trocam de base 0 para base 1', () => {
  expect(toLspPosition({ lineNumber: 3, column: 5 })).toEqual({ line: 2, character: 4 })
  expect(toRange(range)).toEqual(monacoRange)
  expect(toLspChange({ range: monacoRange, text: 'x' })).toEqual({ range, text: 'x' })
})

test('severidade do diagnóstico', () => {
  expect(toMarker({ range, message: 'erro', severity: 1 }).severity).toBe(8)
  expect(toMarker({ range, message: 'aviso', severity: 2 }).severity).toBe(4)
  expect(toMarker({ range, message: 'sem severidade' }).severity).toBe(8)
  expect(toMarker({ range, message: 'm', code: 1000, source: 'Luau' })).toMatchObject({ code: '1000', source: 'Luau' })
})

test('completion usa textEdit quando vem', () => {
  const item = toCompletion(
    { label: 'GetService', kind: 2, textEdit: { range, newText: 'GetService' }, insertTextFormat: 1 },
    { startLineNumber: 1, startColumn: 1, endLineNumber: 1, endColumn: 1 },
  )
  expect(item.range).toEqual(monacoRange)
  expect(item.kind).toBe(0)
  expect(item.insertTextRules).toBeUndefined()
})

test('completion com insert/replace e snippet', () => {
  const item = toCompletion(
    { label: 'for', kind: 15, insertTextFormat: 2, textEdit: { insert: range, replace: range, newText: 'for ${1:i} do\n\t$0\nend' } },
    monacoRange,
  )
  expect(item.insertText).toBe('for ${1:i} do\n\t$0\nend')
  expect(item.insertTextRules).toBe(4)
  expect(item.kind).toBe(27)
})

test('completion sem textEdit usa o range padrão', () => {
  const item = toCompletion({ label: 'workspace', kind: 6, documentation: { kind: 'markdown', value: '**x**' } }, monacoRange)
  expect(item.insertText).toBe('workspace')
  expect(item.range).toEqual(monacoRange)
  expect(item.documentation).toEqual({ value: '**x**' })
})

test('hover aceita os três formatos', () => {
  expect(toHover({ contents: { kind: 'markdown', value: 'a' } }).contents).toEqual([{ value: 'a' }])
  expect(toHover({ contents: 'b' }).contents).toEqual([{ value: 'b' }])
  expect(toHover({ contents: [{ language: 'luau', value: 'local x' }, 'c'], range }).contents).toEqual([
    { value: '```luau\nlocal x\n```' },
    { value: 'c' },
  ])
  expect(toHover({ contents: 'd', range }).range).toEqual(monacoRange)
})

test('tipo de sincronização', () => {
  expect(syncKindOf(2)).toBe(2)
  expect(syncKindOf({ change: 2 })).toBe(2)
  expect(syncKindOf(undefined)).toBe(1)
})

test('URI com espaço e acento ida e volta, no Windows', () => {
  const root = 'C:\\Users\\Ana Maria\\Jogo'
  const uri = toFileUri(root, 'src/ação x.luau')
  expect(uri).toBe('file:///c%3A/Users/Ana%20Maria/Jogo/src/a%C3%A7%C3%A3o%20x.luau')
  expect(relFromUri(root, uri)).toBe('src/ação x.luau')
  expect(relFromUri(root, 'file:///C:/Users/Ana%20Maria/Jogo/a.luau')).toBe('a.luau')
  expect(relFromUri(root, 'file:///c%3A/Users/Outro/a.luau')).toBeNull()
})

test('URI em caminho POSIX e fora do projeto', () => {
  const uri = toFileUri('/home/a b/', 'x/y.luau')
  expect(uri).toBe('file:///home/a%20b/x/y.luau')
  expect(relFromUri('/home/a b', uri)).toBe('x/y.luau')
  expect(relFromUri('/home/a b', 'file:///etc/passwd')).toBeNull()
  expect(relFromUri('/home/a b', 'untitled:1')).toBeNull()
})

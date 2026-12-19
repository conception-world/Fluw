import type { IMarkdownString, IPosition, IRange, editor, languages } from 'monaco-editor/editor/editor.api'

export type LspPosition = { line: number; character: number }
export type LspRange = { start: LspPosition; end: LspPosition }
export type LspTextEdit = { range: LspRange; newText: string }
export type LspDiagnostic = { range: LspRange; message: string; severity?: number; code?: number | string; source?: string }
type MarkupContent = { kind: 'markdown' | 'plaintext'; value: string }
type MarkedString = string | { language: string; value: string }
export type LspCompletionItem = {
  label: string
  kind?: number
  detail?: string
  documentation?: string | MarkupContent
  sortText?: string
  filterText?: string
  insertText?: string
  insertTextFormat?: number
  textEdit?: LspTextEdit | { insert: LspRange; replace: LspRange; newText: string }
  additionalTextEdits?: LspTextEdit[]
  commitCharacters?: string[]
  preselect?: boolean
}
export type LspCompletionList = { isIncomplete: boolean; items: LspCompletionItem[] }
export type LspHover = { contents: MarkupContent | MarkedString | MarkedString[]; range?: LspRange }
export type LspLocation = { uri: string; range: LspRange }
const KIND: Record<number, number> = {
  1: 18, 2: 0, 3: 1, 4: 2, 5: 3, 6: 4, 7: 5, 8: 7, 9: 8, 10: 9, 11: 12, 12: 13, 13: 15,
  14: 17, 15: 27, 16: 19, 17: 20, 18: 21, 19: 23, 20: 16, 21: 14, 22: 6, 23: 10, 24: 11, 25: 24,
}
const SEVERITY: Record<number, number> = { 1: 8, 2: 4, 3: 2, 4: 1 }
const INSERT_AS_SNIPPET = 4

export const toLspPosition = (p: IPosition): LspPosition => ({ line: p.lineNumber - 1, character: p.column - 1 })

export const toRange = (r: LspRange): IRange => ({
  startLineNumber: r.start.line + 1,
  startColumn: r.start.character + 1,
  endLineNumber: r.end.line + 1,
  endColumn: r.end.character + 1,
})

export const toLspChange = (c: { range: IRange; text: string }) => ({
  range: {
    start: { line: c.range.startLineNumber - 1, character: c.range.startColumn - 1 },
    end: { line: c.range.endLineNumber - 1, character: c.range.endColumn - 1 },
  },
  text: c.text,
})

export const toMarker = (d: LspDiagnostic): editor.IMarkerData => ({
  ...toRange(d.range),
  severity: SEVERITY[d.severity ?? 1] ?? 8,
  message: d.message,
  source: d.source,
  code: d.code === undefined ? undefined : String(d.code),
})

const markdown = (doc: string | MarkupContent | undefined): IMarkdownString | string | undefined =>
  doc === undefined ? undefined : typeof doc === 'string' ? doc : { value: doc.value }

export function toCompletion(item: LspCompletionItem, fallback: IRange): languages.CompletionItem {
  const edit = item.textEdit
  return {
    label: item.label,
    kind: KIND[item.kind ?? 1] ?? 18,
    detail: item.detail,
    documentation: markdown(item.documentation),
    insertText: edit?.newText ?? item.insertText ?? item.label,
    insertTextRules: item.insertTextFormat === 2 ? INSERT_AS_SNIPPET : undefined,
    range: edit ? toRange('range' in edit ? edit.range : edit.replace) : fallback,
    sortText: item.sortText,
    filterText: item.filterText,
    additionalTextEdits: item.additionalTextEdits?.map((e) => ({ range: toRange(e.range), text: e.newText })),
    commitCharacters: item.commitCharacters,
    preselect: item.preselect,
  }
}

const marked = (m: MarkedString): IMarkdownString =>
  typeof m === 'string' ? { value: m } : { value: `\`\`\`${m.language}\n${m.value}\n\`\`\`` }

export function toHover(h: LspHover): languages.Hover {
  const c = h.contents
  const contents = Array.isArray(c) ? c.map(marked) : typeof c === 'object' && 'kind' in c ? [{ value: c.value }] : [marked(c)]
  return { contents, range: h.range ? toRange(h.range) : undefined }
}

export const syncKindOf = (sync: number | { change?: number } | undefined) =>
  typeof sync === 'number' ? sync : (sync?.change ?? 1)

const normalize = (path: string) => path.replace(/\\/g, '/').replace(/\/+$/, '')
const encodePath = (path: string) => path.split('/').map(encodeURIComponent).join('/')

export function toFileUri(root: string, rel: string): string {
  const full = `${normalize(root)}/${rel}`
  const drive = /^([a-zA-Z]):(\/.*)$/.exec(full)
  if (drive) return `file:///${drive[1].toLowerCase()}%3A${encodePath(drive[2])}`
  return `file://${encodePath(full.startsWith('/') ? full : `/${full}`)}`
}

export function relFromUri(root: string, uri: string): string | null {
  if (!uri.startsWith('file://')) return null
  let path: string
  try {
    path = decodeURIComponent(uri.slice('file://'.length))
  } catch {
    return null
  }
  const base = normalize(root)
  const windows = /^[a-zA-Z]:/.test(base)
  if (windows) path = path.replace(/^\//, '')
  const prefix = `${base}/`
  const same = windows ? path.toLowerCase().startsWith(prefix.toLowerCase()) : path.startsWith(prefix)
  return same ? path.slice(prefix.length) : null
}

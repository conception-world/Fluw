import { invoke } from '@tauri-apps/api/core'
import { onFsChanged } from '../files/fs'
import { inTauri, listenHere, project } from '../lib/ipc'
import { isLuau } from '../chat/text'
import { modelOf, openFile } from '../editor/editors.svelte'
import { monaco } from '../editor/monaco'
import { JsonRpc, type Transport } from './jsonrpc'
import {
  relFromUri, syncKindOf, toCompletion, toFileUri, toHover, toLspChange, toLspPosition,
  toMarker, toRange, type LspCompletionItem, type LspCompletionList, type LspDiagnostic, type LspHover, type LspLocation,
} from './convert'
import { luau } from './status.svelte'
import { sleeper } from './sleep'
import { toast } from '../ui/toast.svelte'

const SETTINGS = {
  sourcemap: { enabled: true, autogenerate: false, rojoProjectFile: 'default.project.json' },
  platform: { type: 'roblox' },
  diagnostics: { workspace: false },
  completion: { autocompleteEnd: false },
}

const root = (project ?? '').replace(/\\/g, '/')
const listeners = new Set<(message: string) => void>()
const transport: Transport = {
  send: (message) => invoke('lsp_send', { message }),
  onMessage: (cb) => {
    listeners.add(cb)
    return () => listeners.delete(cb)
  },
}

let rpc: JsonRpc | null = null
let syncKind = 1
let wired = false
let launching = false
let subscribed: Promise<unknown> = Promise.resolve()
const opened = new Set<string>()

const ready = () => (luau.state === 'ready' ? rpc : null)
const relOf = (model: monaco.editor.ITextModel) => (model.uri.scheme === 'file' ? model.uri.path.slice(1) : null)
const uriOf = (model: monaco.editor.ITextModel) => {
  const rel = relOf(model)
  return rel === null ? null : toFileUri(root, rel)
}
const isLuauModel = (model: monaco.editor.ITextModel) => model.getLanguageId() === 'luau' && relOf(model) !== null
const docId = (model: monaco.editor.ITextModel) => ({ uri: uriOf(model)! })
const luauModels = () => monaco.editor.getModels().filter(isLuauModel)
const SLEEP_AFTER = 5 * 60_000
const idle = sleeper(SLEEP_AFTER, () => void sleepLuau())
const recount = () => queueMicrotask(() => idle(luauModels().length))

function clearMarkers() {
  for (const m of monaco.editor.getModels()) monaco.editor.setModelMarkers(m, 'luau', [])
}

function didOpen(model: monaco.editor.ITextModel) {
  const uri = uriOf(model)
  if (!rpc || !uri || opened.has(uri)) return
  opened.add(uri)
  rpc.notify('textDocument/didOpen', { textDocument: { uri, languageId: 'luau', version: model.getVersionId(), text: model.getValue() } })
}

function attachModel(model: monaco.editor.ITextModel) {
  if (!isLuauModel(model)) return
  if (luau.state === 'off') void startLuau()
  recount()
  if (ready()) didOpen(model)
  model.onDidChangeContent((e) => {
    const uri = uriOf(model)
    if (!rpc || !uri || !opened.has(uri)) return
    rpc.notify('textDocument/didChange', {
      textDocument: { uri, version: model.getVersionId() },
      contentChanges: syncKind === 2 ? e.changes.map(toLspChange) : [{ text: model.getValue() }],
    })
  })
  model.onWillDispose(() => {
    const uri = uriOf(model)
    if (rpc && uri && opened.delete(uri)) rpc.notify('textDocument/didClose', { textDocument: { uri } })
    recount()
  })
}

function dropConnection() {
  rpc?.dispose()
  rpc = null
  opened.clear()
  clearMarkers()
}

async function handshake() {
  rpc?.dispose()
  opened.clear()
  const r = new JsonRpc(transport)
  rpc = r
  try {
    await connect(r)
  } catch (e) {
    if (rpc !== r) return
    luau.state = 'error'
    luau.detail = String(e instanceof Error ? e.message : e)
  }
}

async function connect(r: JsonRpc) {
  r.onRequest<{ items: { section?: string }[] }>('workspace/configuration', ({ items }) => items.map((item) => (item.section === 'luau-lsp' ? SETTINGS : {})))
  r.onNotification<{ uri: string; diagnostics: LspDiagnostic[] }>('textDocument/publishDiagnostics', (p) => {
    const rel = relFromUri(root, p.uri)
    const model = rel === null ? null : modelOf(rel)
    if (model) monaco.editor.setModelMarkers(model, 'luau', p.diagnostics.map(toMarker))
  })
  const rootUri = toFileUri(root, '').replace(/\/$/, '')
  const result = await r.request<{ capabilities: { textDocumentSync?: number | { change?: number } } }>(
    'initialize',
    {
      processId: null,
      clientInfo: { name: 'Fluw' },
      rootUri,
      workspaceFolders: [{ uri: rootUri, name: root.slice(root.lastIndexOf('/') + 1) || 'project' }],
      capabilities: {
        textDocument: {
          synchronization: { dynamicRegistration: false, didSave: false },
          completion: { completionItem: { snippetSupport: true, documentationFormat: ['markdown', 'plaintext'] } },
          hover: { contentFormat: ['markdown', 'plaintext'] },
          definition: { linkSupport: false },
          publishDiagnostics: {},
        },
        workspace: { configuration: true, workspaceFolders: true, didChangeWatchedFiles: { dynamicRegistration: true } },
      },
    },
    30_000,
  )
  if (rpc !== r) return
  syncKind = syncKindOf(result.capabilities.textDocumentSync)
  r.notify('initialized', {})
  luau.state = 'ready'
  luau.detail = ''
  for (const model of luauModels()) didOpen(model)
}

function registerProviders() {
  monaco.editor.registerEditorOpener({
    openCodeEditor(_source, resource, selection) {
      if (resource.scheme !== 'file') return false
      const range = selection && 'startLineNumber' in selection ? selection : selection ? { startLineNumber: selection.lineNumber, startColumn: selection.column, endLineNumber: selection.lineNumber, endColumn: selection.column } : null
      const length = range && range.startLineNumber === range.endLineNumber && range.endColumn > range.startColumn ? { col: range.startColumn, len: range.endColumn - range.startColumn } : undefined
      void openFile(resource.path.slice(1), range?.startLineNumber, undefined, length)
      return true
    },
  })

  monaco.languages.registerCompletionItemProvider('luau', {
    triggerCharacters: ['.', ':', '"', "'", '/', '@'],
    async provideCompletionItems(model, position, context, token) {
      const r = ready()
      if (!r) return { suggestions: [] }
      const word = model.getWordUntilPosition(position)
      const fallback = { startLineNumber: position.lineNumber, endLineNumber: position.lineNumber, startColumn: word.startColumn, endColumn: word.endColumn }
      const result = await r
        .request<LspCompletionList | LspCompletionItem[] | null>(
          'textDocument/completion',
          { textDocument: docId(model), position: toLspPosition(position), context: { triggerKind: context.triggerKind + 1, triggerCharacter: context.triggerCharacter } },
          undefined,
          token,
        )
        .catch(() => null)
      const items = Array.isArray(result) ? result : (result?.items ?? [])
      return { suggestions: items.map((item) => toCompletion(item, fallback)), incomplete: !Array.isArray(result) && !!result?.isIncomplete }
    },
  })

  monaco.languages.registerHoverProvider('luau', {
    async provideHover(model, position) {
      const r = ready()
      if (!r) return null
      const hover = await r.request<LspHover | null>('textDocument/hover', { textDocument: docId(model), position: toLspPosition(position) }).catch(() => null)
      return hover ? toHover(hover) : null
    },
  })

  monaco.languages.registerDefinitionProvider('luau', {
    async provideDefinition(model, position) {
      const r = ready()
      if (!r) return []
      const result = await r.request<LspLocation | LspLocation[] | null>('textDocument/definition', { textDocument: docId(model), position: toLspPosition(position) }).catch(() => null)
      const out: monaco.languages.Location[] = []
      for (const loc of result ? (Array.isArray(result) ? result : [result]) : []) {
        const rel = relFromUri(root, loc.uri)
        if (rel !== null) out.push({ uri: monaco.Uri.file(rel), range: toRange(loc.range) })
      }
      return out
    },
  })
}

export function wireLuau(): () => void {
  if (!inTauri || wired) return () => {}
  wired = true
  registerProviders()
  const subscriptions = [
    listenHere<string>('lsp:error', (e) => {
      luau.detail = e.payload
    }),
    listenHere<string>('lsp:message', (e) => listeners.forEach((cb) => cb(e.payload))),
    listenHere<string>('lsp:status', (e) => {
      const state = e.payload
      if (state === 'starting') {
        luau.state = 'starting'
        luau.detail = ''
      } else if (state === 'ready') {
        void handshake()
      } else if (state === 'error') {
        dropConnection()
        luau.state = 'error'
        if (!luau.detail) luau.detail = 'luau-lsp stopped'
        if (!launching) offerRetry(`The Luau language server stopped. ${luau.detail}`)
      } else if (!launching) {
        dropConnection()
        luau.state = 'off'
        luau.detail = ''
      }
    }),
    onFsChanged((paths) => {
      const r = ready()
      if (!r) return
      const changes = paths
        .filter((rel) => rel === 'sourcemap.json' || rel.endsWith('.luaurc') || isLuau(rel))
        .map((rel) => ({ uri: toFileUri(root, rel), type: 2 }))
        .filter((c) => !opened.has(c.uri))
      if (changes.length) r.notify('workspace/didChangeWatchedFiles', { changes })
    }),
  ]
  subscribed = Promise.all(subscriptions)
  monaco.editor.onDidCreateModel(attachModel)
  for (const model of luauModels()) attachModel(model)
  return () => void Promise.all(subscriptions).then((offs) => offs.forEach((off) => off()))
}

const offerRetry = (text: string) => toast(text, 15000, { label: 'Retry', run: () => void restartLuau() })

export async function startLuau() {
  if (!inTauri || launching) return
  launching = true
  luau.state = 'starting'
  luau.detail = ''
  try {
    await subscribed
    const warning = await invoke<string | null>('lsp_start', { project: root })
    if (warning) offerRetry(warning)
  } catch (e) {
    dropConnection()
    luau.state = 'error'
    luau.detail = String(e)
    offerRetry(`The Luau language server didn't start. ${luau.detail}`)
  } finally {
    launching = false
  }
}

async function sleepLuau() {
  if (launching || luauModels().length || (luau.state !== 'ready' && luau.state !== 'starting')) return
  dropConnection()
  luau.state = 'off'
  luau.detail = ''
  await invoke('lsp_stop').catch(() => {})
}

export async function restartLuau() {
  if (!inTauri) return
  dropConnection()
  luau.state = 'starting'
  luau.detail = ''
  launching = true
  await invoke('lsp_stop').catch(() => {})
  launching = false
  await startLuau()
}

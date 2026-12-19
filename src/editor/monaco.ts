import * as monaco from 'monaco-editor'
import { MenuId, MenuRegistry } from 'monaco-editor/platform/actions/common/actions.js'
import { ContextKeyExpr } from 'monaco-editor/platform/contextkey/common/contextkey.js'
import EditorWorker from 'monaco-editor/editor/editor.worker?worker'
import JsonWorker from 'monaco-editor/language/json/json.worker?worker'
import TsWorker from 'monaco-editor/language/typescript/ts.worker?worker'
import CssWorker from 'monaco-editor/language/css/css.worker?worker'
import HtmlWorker from 'monaco-editor/language/html/html.worker?worker'
import { registerLuau } from './luau'
import { fluwTheme } from './theme'

;(globalThis as { MonacoEnvironment?: unknown }).MonacoEnvironment = {
  getWorker: (_: unknown, label: string) => {
    if (label === 'json') return new JsonWorker()
    if (label === 'typescript' || label === 'javascript') return new TsWorker()
    if (label === 'css' || label === 'scss' || label === 'less') return new CssWorker()
    if (label === 'html' || label === 'handlebars' || label === 'razor') return new HtmlWorker()
    return new EditorWorker()
  },
}

registerLuau(monaco)
monaco.editor.defineTheme('fluw', fluwTheme())
monaco.editor.setTheme('fluw')
for (const item of MenuRegistry.getMenuItems(MenuId.EditorContext)) {
  const peek = item.submenu && typeof item.title === 'string' && item.title === 'Peek'
  if (peek || item.command?.id === 'editor.action.rename') item.when = ContextKeyExpr.false()
}
monaco.editor.addKeybindingRule({ keybinding: monaco.KeyCode.F2, command: '-editor.action.rename' })
void document.fonts.ready.then(() => monaco.editor.remeasureFonts())

export const EDITOR_OPTIONS: monaco.editor.IStandaloneEditorConstructionOptions = {
  automaticLayout: true,
  minimap: { enabled: false },
  fontFamily: "'IBM Plex Mono', ui-monospace, monospace",
  fontSize: 13,
  lineHeight: 20,
  fontLigatures: false,
  tabSize: 4,
  insertSpaces: false,
  detectIndentation: false,
  wordWrap: 'off',
  stickyScroll: { enabled: true },
  scrollBeyondLastLine: false,
  fixedOverflowWidgets: true,
  renderLineHighlight: 'line',
  padding: { top: 8, bottom: 8 },
}

export type CodePrefs = { codeSize: number; tabSize: number; wordWrap: boolean }

export function applyCodePrefs({ codeSize, tabSize, wordWrap }: CodePrefs) {
  const options = { fontSize: codeSize, lineHeight: Math.round((codeSize * 20) / 13), tabSize, wordWrap: wordWrap ? ('on' as const) : ('off' as const) }
  Object.assign(EDITOR_OPTIONS, options)
  for (const editor of monaco.editor.getEditors()) editor.updateOptions(options)
  for (const model of monaco.editor.getModels()) model.updateOptions({ tabSize })
}

export { monaco }

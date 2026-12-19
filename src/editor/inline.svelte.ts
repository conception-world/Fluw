import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { chats } from '../chat/state.svelte'
import { inTauri, project } from '../lib/ipc'
import { toast } from '../ui/toast.svelte'
import { CONTEXT, MAX_LINES, hunks, inlineId, inlinePrompt, rangeChanged, replyCode, type Block } from './inline'
import { monaco } from './monaco'

type Payload = { text?: string; done?: boolean; error?: string }
type Phase = 'idle' | 'ask' | 'busy' | 'review'

let serial = 0

const defaultModel = () => chats.list.find((c) => c.id === chats.current)?.model ?? ''

export class Inline {
  phase = $state<Phase>('idle')
  prompt = $state('')
  top = $state(0)
  since = $state<number | null>(null)
  blocks = $state(0)

  private tracked: string | null = null
  private sent = ''
  private reply = ''
  private code: string[] = []
  private id = ''
  private unlisten: UnlistenFn | null = null
  private marks: monaco.editor.IEditorDecorationsCollection | null = null
  private zones: string[] = []
  private readOnly = false
  private subs: monaco.IDisposable[] = []

  constructor(
    private editor: monaco.editor.IStandaloneCodeEditor,
    private path: () => string | null,
  ) {
    this.subs.push(
      editor.onDidScrollChange(() => this.place()),
      editor.onDidChangeModel(() => this.close(false)),
      editor.onKeyDown((e) => {
        if (this.phase !== 'review') return
        if (e.keyCode === monaco.KeyCode.Tab) this.consume(e, () => this.accept())
        else if (e.keyCode === monaco.KeyCode.Escape) this.consume(e, () => this.reject())
      }),
    )
  }

  private consume(e: monaco.IKeyboardEvent, run: () => void) {
    e.preventDefault()
    e.stopPropagation()
    run()
  }

  private range() {
    const model = this.editor.getModel()
    return model && this.tracked ? model.getDecorationRange(this.tracked) : null
  }

  private place() {
    const range = this.range()
    if (!range) return
    const pos = this.editor.getScrolledVisiblePosition({ lineNumber: range.startLineNumber, column: 1 })
    if (!pos) return
    if (pos.top - 44 >= 4) return void (this.top = pos.top - 44)
    const last = this.editor.getScrolledVisiblePosition({ lineNumber: range.endLineNumber, column: 1 })
    this.top = (last?.top ?? pos.top) + (last?.height ?? 20) + 4
  }

  open() {
    const model = this.editor.getModel()
    if (!model || !this.path()) return
    if (this.phase !== 'idle') return
    if (this.editor.getOption(monaco.editor.EditorOption.readOnly)) return toast('This file is read-only')
    const sel = this.editor.getSelection()
    if (!sel) return
    const start = sel.startLineNumber
    const end = !sel.isEmpty() && sel.endColumn === 1 && sel.endLineNumber > start ? sel.endLineNumber - 1 : sel.endLineNumber
    if (end - start + 1 > MAX_LINES) return toast(`Select up to ${MAX_LINES} lines`)
    const range = new monaco.Range(start, 1, end, model.getLineMaxColumn(end))
    this.sent = model.getValueInRange(range)
    this.tracked = model.deltaDecorations([], [{ range, options: { stickiness: monaco.editor.TrackedRangeStickiness.NeverGrowsWhenTypingAtEdges } }])[0]
    this.prompt = ''
    this.phase = 'ask'
    this.place()
  }

  async send() {
    const ask = this.prompt.trim()
    const model = this.editor.getModel()
    const range = this.range()
    const path = this.path()
    if (!ask || !model || !range || !path || this.phase !== 'ask') return
    const from = range.startLineNumber
    const lines = model.getLinesContent()
    const prompt = inlinePrompt({
      path,
      from,
      lang: model.getLanguageId(),
      before: lines.slice(Math.max(0, from - 1 - CONTEXT), from - 1),
      lines: this.sent.split(/\r?\n/),
      after: lines.slice(range.endLineNumber, range.endLineNumber + CONTEXT),
      ask,
    })
    this.id = inlineId(++serial)
    this.reply = ''
    this.since = Date.now()
    this.phase = 'busy'
    const id = this.id
    try {
      if (inTauri) {
        this.unlisten = await listen<Payload>(`inline:${id}`, (e) => this.onEvent(id, e.payload))
        await invoke('inline_edit', { project: project ?? '', id, prompt, model: defaultModel() })
      } else {
        setTimeout(() => {
          this.onEvent(id, { text: '```\n' + this.sent.replace(/\bx\b/g, 'count') + '\n```' })
          this.onEvent(id, { done: true })
        }, 600)
      }
    } catch (e) {
      this.fail(id, String(e))
    }
  }

  private onEvent(id: string, p: Payload) {
    if (id !== this.id || this.phase !== 'busy') return
    if (p.text) this.reply += p.text
    if (p.error) this.fail(id, p.error)
    else if (p.done) this.finish()
  }

  private fail(id: string, message: string) {
    if (id !== this.id || this.phase !== 'busy') return
    this.dropListener()
    this.phase = 'ask'
    toast(message)
  }

  private dropListener() {
    this.unlisten?.()
    this.unlisten = null
  }

  private finish() {
    this.dropListener()
    const model = this.editor.getModel()
    const range = this.range()
    if (!model || !range) return this.close(false)
    if (rangeChanged(this.sent, model.getValueInRange(range))) {
      toast('The file changed, try again')
      return this.close(true)
    }
    const code = replyCode(this.reply)
    if (!code) {
      this.phase = 'ask'
      return toast("The AI didn't return code, try again")
    }
    const blocks = hunks(this.sent.split(/\r?\n/), code)
    if (!blocks.length) {
      this.phase = 'ask'
      return toast("The AI didn't change anything")
    }
    this.code = code
    this.blocks = blocks.length
    this.show(range.startLineNumber, blocks)
    this.phase = 'review'
    this.editor.focus()
  }

  private show(start: number, blocks: Block[]) {
    const decorations: monaco.editor.IModelDeltaDecoration[] = []
    for (const b of blocks) {
      for (let i = 0; i < b.del; i++) {
        const line = start + b.at + i
        decorations.push({ range: new monaco.Range(line, 1, line, 1), options: { isWholeLine: true, className: 'fluw-inline-del' } })
      }
    }
    this.marks = this.editor.createDecorationsCollection(decorations)
    const info = this.editor.getOption(monaco.editor.EditorOption.fontInfo)
    this.readOnly = this.editor.getOption(monaco.editor.EditorOption.readOnly)
    this.editor.updateOptions({ readOnly: true })
    this.editor.changeViewZones((accessor) => {
      for (const b of blocks) {
        if (!b.add.length) continue
        const node = document.createElement('div')
        node.className = 'fluw-inline-add'
        node.style.fontFamily = info.fontFamily
        node.style.fontSize = `${info.fontSize}px`
        node.style.lineHeight = `${info.lineHeight}px`
        for (const text of b.add) {
          const row = document.createElement('div')
          row.className = 'fluw-inline-row'
          row.textContent = text === '' ? ' ' : text
          node.append(row)
        }
        this.zones.push(accessor.addZone({ afterLineNumber: start + b.at + b.del - 1, heightInLines: b.add.length, domNode: node }))
      }
    })
    this.editor.revealLineInCenterIfOutsideViewport(start + blocks[0].at)
  }

  accept() {
    const model = this.editor.getModel()
    const range = this.range()
    if (this.phase !== 'review' || !model || !range) return
    const stale = rangeChanged(this.sent, model.getValueInRange(range))
    this.clearReview()
    if (stale) {
      toast('The file changed, try again')
      return this.close(true)
    }
    const total = model.getLineCount()
    let target = range
    let text = this.code.join('\n')
    if (!this.code.length) {
      if (range.endLineNumber < total) target = new monaco.Range(range.startLineNumber, 1, range.endLineNumber + 1, 1)
      else if (range.startLineNumber > 1) target = new monaco.Range(range.startLineNumber - 1, model.getLineMaxColumn(range.startLineNumber - 1), range.endLineNumber, range.endColumn)
      text = ''
    }
    this.editor.pushUndoStop()
    this.editor.executeEdits('fluw-inline', [{ range: target, text }])
    this.editor.pushUndoStop()
    this.close(true)
  }

  reject() {
    this.close(true)
  }

  stop() {
    if (this.phase !== 'busy') return
    const id = this.id
    this.dropListener()
    this.id = ''
    this.phase = 'ask'
    if (inTauri) void invoke('inline_stop', { id }).catch(() => {})
  }

  private clearReview() {
    this.marks?.clear()
    this.marks = null
    if (this.zones.length) {
      const zones = this.zones
      this.editor.changeViewZones((accessor) => zones.forEach((z) => accessor.removeZone(z)))
      this.zones = []
    }
    if (this.phase === 'review') this.editor.updateOptions({ readOnly: this.readOnly })
  }

  close(focus: boolean) {
    if (this.phase === 'busy' && inTauri) void invoke('inline_stop', { id: this.id }).catch(() => {})
    this.dropListener()
    this.clearReview()
    const model = this.editor.getModel()
    if (this.tracked && model) model.deltaDecorations([this.tracked], [])
    this.tracked = null
    this.id = ''
    this.phase = 'idle'
    this.prompt = ''
    this.since = null
    if (focus) this.editor.focus()
  }

  dispose() {
    this.close(false)
    this.subs.forEach((s) => s.dispose())
  }
}

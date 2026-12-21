<script module lang="ts">
  import { declareElsewhere } from '../lib/commands.svelte'

  const ASK_AI = { id: 'editor.askAi', label: 'Ask the AI', keys: 'Mod+L' }
  const EDIT_WITH_AI = { id: 'editor.inlineEdit', label: 'Edit with AI', keys: 'Mod+I' }
  declareElsewhere([ASK_AI, EDIT_WITH_AI])
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import type * as Monaco from 'monaco-editor'
  import { loadMonaco } from './lazy'
  import Eye from '@lucide/svelte/icons/eye'
  import Minus from '@lucide/svelte/icons/minus'
  import X from '@lucide/svelte/icons/x'
  import { frame, setLayout } from '../frame/layout.svelte'
  import { closePane, minimizePane } from '../lib/layout'
  import IconButton from '../ui/IconButton.svelte'
  import MarkdownView from './MarkdownView.svelte'
  import ModelView from './ModelView.svelte'
  import DiffView from '../git/DiffView.svelte'
  import BoardView from '../workspace/BoardView.svelte'
  import CanvasView from '../workspace/CanvasView.svelte'
  import { isMarkdown, showsReadOnly, tabKind, tabSource } from './tabs'
  import { ask } from '../chat/state.svelte'
  import { selectionBlock } from '../chat/ask'
  import { toast } from '../ui/toast.svelte'
  import { pressed, register, runKeys } from '../lib/commands.svelte'
  import InlineEdit from './InlineEdit.svelte'
  import type { Inline } from './inline.svelte'
  import DiskBar from './DiskBar.svelte'
  import ReadOnly from '../frame/ReadOnly.svelte'
  import { access } from '../lib/access.svelte'
  import Tabs from './Tabs.svelte'
  import { editors, keepMine, openPreview, modelOf, reloadFromDisk, saveAs, canSaveAs } from './editors.svelte'
  import { luau } from '../lsp/status.svelte'
  import { canSplit, dropRight, focus, moveTab, type Group } from './groups'

  let { group }: { group: Group } = $props()

  let host: HTMLDivElement
  let editor = $state.raw<Monaco.editor.IStandaloneCodeEditor | null>(null)
  let inline = $state.raw<Inline | null>(null)
  let zone = $state<'center' | 'right' | null>(null)
  let booting = false
  let gone = false
  let teardown: (() => void) | null = null

  const wantsCode = $derived(!!group.active && tabKind(group.active) === 'text')

  $effect(() => {
    if (wantsCode && !booting) void boot()
  })

  onMount(() => () => {
    gone = true
    teardown?.()
  })

  async function boot() {
    booting = true
    const [{ monaco, EDITOR_OPTIONS }, { Inline }] = await Promise.all([loadMonaco(), import('./inline.svelte')])
    if (gone) return
    const ed = monaco.editor.create(host, EDITOR_OPTIONS)
    ed.addCommand(monaco.KeyCode.F1, () => {})
    ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyP, () => runKeys('Mod+P'))
    ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyMod.Shift | monaco.KeyCode.KeyP, () => runKeys('Mod+Shift+P'))
    host.addEventListener('keydown', ownKey, true)
    ed.addAction({
      id: 'fluw.askAi',
      label: 'Ask the AI',
      precondition: 'editorHasSelection',
      contextMenuGroupId: '9_cutcopypaste',
      contextMenuOrder: 10,
      run: askSelection,
    })
    inline = new Inline(ed, () => (group.active && tabKind(group.active) === 'text' ? group.active : null))
    ed.addAction({
      id: 'fluw.inlineEdit',
      label: 'Edit with AI',
      precondition: '!editorReadonly',
      contextMenuGroupId: '9_cutcopypaste',
      contextMenuOrder: 11,
      run: () => inline?.open(),
    })
    ed.onDidFocusEditorWidget(() => focus(editors, group.id))
    const unregister = register({
      id: `chat.askSelection.${group.id}`,
      label: 'Ask the AI',
      when: () => paneOpen && editors.activeGroup === group.id && !!editor && !editor.getSelection()?.isEmpty(),
      run: () => askSelection(),
    })
    const unregisterInline = register({
      id: `editor.inlineEdit.${group.id}`,
      label: 'Edit with AI',
      when: () => paneOpen && !access.readOnly && editors.activeGroup === group.id && !!editor && !!group.active && tabKind(group.active) === 'text',
      run: () => inline?.open(),
    })
    teardown = () => {
      host.removeEventListener('keydown', ownKey, true)
      unregister()
      unregisterInline()
      inline?.dispose()
      ed.dispose()
    }
    editor = ed
  }

  function ownKey(e: KeyboardEvent) {
    if (e.repeat || !editor?.hasTextFocus()) return
    const act = pressed(e, ASK_AI) && !editor.getSelection()?.isEmpty() ? () => askSelection() : pressed(e, EDIT_WITH_AI) && !access.readOnly ? () => inline?.open() : null
    if (!act) return
    e.preventDefault()
    e.stopPropagation()
    act()
  }

  function askSelection(ed: Monaco.editor.ICodeEditor = editor!) {
    const sel = ed.getSelection()
    const model = ed.getModel()
    if (!sel || sel.isEmpty() || !group.active) return
    const to = sel.endColumn === 1 && sel.endLineNumber > sel.startLineNumber ? sel.endLineNumber - 1 : sel.endLineNumber
    void ask({ text: selectionBlock(group.active, sel.startLineNumber, to, model!.getValueInRange(sel)) }).catch((e) => toast(String(e)))
  }

  const views = new Map<string, Monaco.editor.ICodeEditorViewState | null>()
  let shown: string | null = null
  let revealed = 0

  $effect(() => {
    const path = group.active && tabKind(group.active) === 'text' ? group.active : null
    if (!editor || path === shown) return
    if (shown) views.set(shown, editor.saveViewState())
    shown = path
    editor.setModel(path ? modelOf(path) : null)
    const saved = path ? views.get(path) : null
    if (saved) editor.restoreViewState(saved)
    if (editors.activeGroup === group.id) editor.focus()
  })

  $effect(() => {
    editor?.updateOptions({ readOnly: access.readOnly })
  })

  const paneOpen = $derived(frame.effective.editor.mode === 'docked')

  $effect(() => {
    if (!paneOpen || !editor) return
    editor.layout()
    untrack(() => editors.activeGroup === group.id && group.active && tabKind(group.active) === 'text' && editor?.focus())
  })

  $effect(() => {
    for (const key of views.keys()) if (!group.tabs.includes(key) && key !== group.active) views.delete(key)
  })

  $effect(() => {
    const r = editors.reveal
    if (!editor || !r || r.nonce === revealed || r.path !== group.active || editors.activeGroup !== group.id) return
    revealed = r.nonce
    editor.revealLineInCenter(r.line)
    if (r.col && r.len) editor.setSelection({ startLineNumber: r.line, startColumn: r.col, endLineNumber: r.line, endColumn: r.col + r.len })
    else editor.setPosition({ lineNumber: r.line, column: 1 })
  })

  const kind = $derived(group.active ? tabKind(group.active) : 'text')
  const markdownTab = $derived(!!group.active && kind === 'text' && isMarkdown(group.active))

  function over(e: DragEvent) {
    e.preventDefault()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    zone = canSplit(editors) && e.clientX > box.left + box.width * 0.7 ? 'right' : 'center'
  }

  function drop(e: DragEvent) {
    e.preventDefault()
    const drag = editors.drag
    const at = zone
    zone = null
    editors.drag = null
    if (!drag) return
    if (at === 'right') dropRight(editors, drag.path, drag.from, group.id)
    else moveTab(editors, drag.path, drag.from, group.id)
  }
</script>

<div class="group">
  <div class="head">
    <Tabs {group} />
    {#if editors.activeGroup === group.id && (luau.state === 'starting' || luau.state === 'error')}
      <span class="lsp" class:bad={luau.state === 'error'} role="img" aria-label={luau.state === 'error' ? `Luau language server error: ${luau.detail}` : 'Luau language server starting'} title={luau.state === 'error' ? luau.detail : 'Starting Luau language server'}></span>
    {/if}
    {#if markdownTab}
      <IconButton icon={Eye} label="Open preview" keys="Mod+Shift+V" size={28} onclick={() => openPreview(group.active!)} />
    {/if}
    {#if editors.groups[editors.groups.length - 1]?.id === group.id}
      <IconButton icon={Minus} label="Minimize" size={28} onclick={() => setLayout(minimizePane(frame.layout, 'editorPane'), { now: true })} />
      <IconButton icon={X} label="Close" size={28} onclick={() => setLayout(closePane(frame.layout, 'editorPane'), { now: true })} />
    {/if}
  </div>
  {#if group.active && editors.docs[group.active]?.disk === 'changed'}
    <DiskBar onreload={() => void reloadFromDisk(group.active!)} onkeep={() => void keepMine(group.active!)} />
  {/if}
  {#if access.readOnly && showsReadOnly(group.active ?? '')}
    <ReadOnly onsaveas={group.active && canSaveAs(group.active) ? () => void saveAs(group.active!).catch((e) => toast(String(e))) : null} />
  {/if}
  <div class="body">
    <div class="host" class:hidden={kind !== 'text'} bind:this={host}></div>
    {#if inline}<InlineEdit {inline} />{/if}
    {#if kind === 'preview'}<MarkdownView path={tabSource(group.active!)} />{/if}
    {#if kind === 'diff'}{#key group.active}<DiffView tab={group.active!} />{/key}{/if}
    {#if kind === 'model'}{#key group.active}<ModelView path={tabSource(group.active!)} />{/key}{/if}
    {#if kind === 'note'}{#key group.active}{#await import('../workspace/NoteView.svelte') then { default: NoteView }}<NoteView path={tabSource(group.active!)} />{/await}{/key}{/if}
    {#if kind === 'board'}{#key group.active}<BoardView path={tabSource(group.active!)} />{/key}{/if}
    {#if kind === 'canvas'}{#key group.active}<CanvasView path={tabSource(group.active!)} />{/key}{/if}
    {#if editors.drag}
      <div class="drop" role="presentation" ondragover={over} ondragleave={() => (zone = null)} ondrop={drop}>
        {#if zone}<div class="hint {zone}"></div>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .group { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; overflow: hidden; border-radius: inherit; }
  .head { flex: none; display: flex; align-items: center; gap: 4px; padding-right: 4px; }
  .lsp { flex: none; width: 8px; height: 8px; margin: 0 6px; border-radius: 50%; background: var(--t3); }
  .lsp.bad { background: var(--bad); }
  .hidden { visibility: hidden; }
  .body { position: relative; flex: 1; min-height: 0; }
  .host { position: absolute; inset: 0; }
  .drop { position: absolute; inset: 0; z-index: 5; }
  .hint { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--acc) 22%, transparent); box-shadow: inset 0 0 0 1px var(--acc); border-radius: var(--r-ctl); }
  .hint.center { inset: 0; }
  .hint.right { left: 70%; right: 0; }
</style>

<script lang="ts">
  import { onMount } from 'svelte'
  import type * as Monaco from 'monaco-editor'
  import { loadMonaco } from '../editor/lazy'
  import { parseDiffKey } from '../editor/tabs'
  import { isLuau } from '../chat/text'
  import { binaryMessage, git } from './git.svelte'
  import { repoCommitDiff, repoDiff, type DiffTexts } from './ipc'

  let { tab }: { tab: string } = $props()

  let host: HTMLDivElement
  let api: typeof import('../editor/monaco').monaco | null = null
  let editor = $state.raw<Monaco.editor.IStandaloneDiffEditor | null>(null)
  let left: Monaco.editor.ITextModel | null = null
  let right: Monaco.editor.ITextModel | null = null
  let note = $state('')
  let token = 0

  const target = $derived(parseDiffKey(tab))
  const live = $derived(target?.scope === 'working' || target?.scope === 'staged')

  function show(texts: DiffTexts, path: string) {
    if (texts.binary) {
      note = texts.left === '' && texts.right === '' ? binaryMessage(path) : 'Binary file'
      return
    }
    note = ''
    const lang = isLuau(path) ? 'luau' : undefined
    if (!left || !right) {
      left = api!.editor.createModel(texts.left, lang)
      right = api!.editor.createModel(texts.right, lang)
      editor?.setModel({ original: left, modified: right })
      return
    }
    if (left.getValue() !== texts.left) left.setValue(texts.left)
    if (right.getValue() !== texts.right) right.setValue(texts.right)
  }

  async function refresh() {
    if (!target) return
    const mine = ++token
    try {
      const texts = target.scope === 'working' || target.scope === 'staged' ? await repoDiff(target.path, target.scope === 'staged') : await repoCommitDiff(target.scope, target.path)
      if (mine === token) show(texts, target.path)
    } catch (e) {
      if (mine === token) note = String(e)
    }
  }

  onMount(() => {
    let gone = false
    void loadMonaco().then(({ monaco, EDITOR_OPTIONS }) => {
      if (gone) return
      api = monaco
      editor = monaco.editor.createDiffEditor(host, {
        ...EDITOR_OPTIONS,
        readOnly: true,
        originalEditable: false,
        renderSideBySide: true,
        renderSideBySideInlineBreakpoint: 480,
        renderIndicators: false,
        minimap: { enabled: false },
        enableSplitViewResizing: true,
        renderOverviewRuler: false,
      })
    })
    return () => {
      gone = true
      token++
      editor?.setModel(null)
      left?.dispose()
      right?.dispose()
      editor?.dispose()
      editor = left = right = null
    }
  })

  $effect(() => {
    if (live) void git.rev
    if (editor) void refresh()
  })
</script>

<div class="diff">
  <div class="host" class:hidden={!!note} bind:this={host}></div>
  {#if note}<p class="note" role="status">{note}</p>{/if}
</div>

<style>
  .diff { position: absolute; inset: 0; background: var(--surface); }
  .host { position: absolute; inset: 0; }
  .hidden { visibility: hidden; }
  .note { position: absolute; inset: 0; margin: 0; display: grid; place-items: center; color: var(--t3); font-size: 13px; }
</style>

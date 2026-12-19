<script lang="ts">
  import { AlertTriangle, Book, Bot, Box, ChevronDown, ChevronRight, File, FileText, Globe, Image, Layers, List, Pencil, Plug, Plus, Search, SquareKanban, Terminal, Workflow } from '@lucide/svelte'
  import Tally from './Tally.svelte'
  import { describe, diff, isAgent, relative, tally } from './tools'
  import { baseName, clip } from './view'
  import { openPath } from './ipc'
  import { project } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import type { Tool } from './types'

  let { tool, working }: { tool: Tool; working: boolean } = $props()

  const ICONS = { file: File, pencil: Pencil, plus: Plus, terminal: Terminal, search: Search, globe: Globe, bot: Bot, plug: Plug, list: List, book: Book, note: FileText, kanban: SquareKanban, canvas: Workflow, layers: Layers, image: Image, box: Box }

  let open = $state(false)
  const line = $derived(describe(tool))
  const Icon = $derived(ICONS[line.icon])
  const counts = $derived.by(() => {
    const d = diff(tool)
    return d ? tally(d) : null
  })
  const agent = $derived(isAgent(tool))
  const phase = $derived(tool.result === undefined ? (working ? 'running' : 'idle') : tool.error ? 'failed' : 'done')
  const detail = $derived(tool.result ?? '')
  const expandable = $derived(detail !== '' || tool.images.length > 0)

  const toggle = () => {
    if (expandable) open = !open
  }
  const key = (e: KeyboardEvent) => {
    if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault()
      toggle()
    }
  }
  const openFile = (e: Event) => {
    e.preventDefault()
    e.stopPropagation()
    if (line.file) void openPath(line.file).catch((err) => toast(String(err)))
  }
</script>

<div class="step" class:clickable={expandable} role="button" tabindex="0" aria-expanded={expandable ? open : undefined} onclick={toggle} onkeydown={key}>
  {#if phase === 'failed' && !agent}
    <AlertTriangle size={16} strokeWidth={1.5} class="bad" />
  {:else}
    <span class="ic" class:spin={phase === 'running'}><Icon size={16} strokeWidth={1.5} /></span>
  {/if}
  <span class="verb">{line.verb}</span>
  {#if line.file}
    <a class="file" href="#file" onclick={openFile} title={line.file}>{relative(line.file, project ?? '') === line.file ? baseName(line.file) : relative(line.file, project ?? '')}</a>
  {:else if line.code}
    <code>{line.target}</code>
  {:else if line.target}
    <span class="target">{line.target}</span>
  {/if}
  {#if counts}<Tally added={counts.added} removed={counts.removed} />{/if}
  {#if agent && phase !== 'idle'}<span class="phase {phase}">{phase}</span>{/if}
  {#if expandable}
    <span class="chev">{#if open}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}</span>
  {/if}
</div>
{#if open}
  <div class="detail">
    {#if detail}<pre>{clip(detail)}</pre>{/if}
    {#each tool.images as src (src)}<img {src} alt="" />{/each}
  </div>
{/if}

<style>
  .step { display: flex; align-items: center; gap: 8px; height: 28px; font-size: 13px; color: var(--t2); border-radius: 6px; min-width: 0; }
  .step.clickable { cursor: pointer; }
  .ic { display: grid; color: var(--t3); }
  .step :global(.bad) { color: var(--bad); flex: none; }
  .spin { animation: spin 2.4s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .verb { flex: none; }
  .target { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t1); }
  .file { font: 12.5px var(--font-code); color: var(--t1); text-decoration: none; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file:hover { text-decoration: underline; text-decoration-color: var(--t3); }
  code { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .chev { display: grid; color: var(--t3); }
  .phase { font: 12px/16px var(--font-code); color: var(--t3); }
  .phase.done { color: var(--good); }
  .phase.failed { color: var(--bad); }
  .detail { margin: 2px 0 6px 24px; display: flex; flex-direction: column; gap: 8px; user-select: text; }
  pre { margin: 0; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--well); font: 12.5px/20px var(--font-code); color: var(--t2); white-space: pre-wrap; word-break: break-word; max-height: 320px; overflow: auto; }
  img { max-width: 100%; border-radius: var(--r-ctl); }
</style>

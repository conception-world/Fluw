<script lang="ts">
  import { ChevronDown, Pencil } from '@lucide/svelte'
  import Tally from './Tally.svelte'
  import DiffLines from './DiffLines.svelte'
  import { diff, relative, tally } from './tools'
  import { isLuau } from './text'
  import { openPath } from './ipc'
  import { project } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import type { Tool } from './types'

  const LIMIT = 12

  let { tool }: { tool: Tool } = $props()

  let expanded = $state(false)
  const path = $derived(typeof tool.input.file_path === 'string' ? tool.input.file_path : '')
  const lines = $derived(diff(tool) ?? [])
  const counts = $derived(tally(lines))
  const shown = $derived(expanded ? lines : lines.slice(0, LIMIT))
  const hidden = $derived(lines.length - shown.length)
  const numbered = $derived(tool.name === 'Write')
  const highlight = $derived(isLuau(path))
  const verb = $derived(tool.name === 'Write' ? 'Created' : 'Edited')
</script>

<div class="edit">
  <div class="edit-head">
    <Pencil size={16} strokeWidth={1.5} />{verb}
    <span class="file">{relative(path, project ?? '')}</span>
    <Tally added={counts.added} removed={counts.removed} />
    <button class="open" onclick={() => void openPath(path).catch((e) => toast(String(e)))}>Open</button>
  </div>
  <DiffLines lines={shown} {numbered} {highlight} />
  {#if hidden > 0}
    <button class="more-lines" onclick={() => (expanded = true)}>
      <ChevronDown size={14} strokeWidth={1.5} />{hidden} more {hidden === 1 ? 'line' : 'lines'}
    </button>
  {/if}
</div>

<style>
  .edit { border-radius: var(--r-card); background: var(--well); box-shadow: inset 0 0 0 1px var(--hair); overflow: hidden; }
  .edit-head { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; font-size: 13px; color: var(--t2); }
  .edit-head :global(svg) { color: var(--t3); flex: none; }
  .file { font: 12.5px var(--font-code); color: var(--t1); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .open { margin-left: auto; height: 28px; padding: 0 8px; border-radius: 6px; font-size: 12px; color: var(--t3); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .open:hover { background: var(--raised); color: var(--t1); }
  .more-lines { display: flex; align-items: center; gap: 8px; width: 100%; height: 32px; padding: 0 12px; font-size: 12px; color: var(--t3); box-shadow: inset 0 1px 0 var(--hair); transition: color var(--fast) var(--ease); }
  .more-lines:hover { color: var(--t1); }
</style>

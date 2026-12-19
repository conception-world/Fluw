<script lang="ts">
  import { Undo2 } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import DiffLines from '../chat/DiffLines.svelte'
  import { isLuau } from '../chat/text'
  import type { FileChange, FileDiff } from '../chat/types'

  let {
    diff,
    change,
    ondiscard,
  }: { diff: FileDiff | null; change: FileChange | undefined; ondiscard: (hunk: number | null) => void } = $props()

  const whole = $derived(change?.status !== 'modified')
</script>

{#if diff && change}
  <div class="pane">
    <div class="top">
      <span class="path">{diff.path}</span>
      <Button variant="ghost" icon={Undo2} onclick={() => ondiscard(null)}>Discard file</Button>
    </div>
    {#if diff.binary}
      <p class="note">Binary file</p>
    {:else}
      {#each diff.hunks as h, i (i)}
        <section class="hunk">
          <div class="bar">
            <span class="line">Line {change.status === 'deleted' ? h.oldStart : h.newStart}</span>
            {#if !whole}<Button variant="ghost" onclick={() => ondiscard(i)}>Discard</Button>{/if}
          </div>
          <DiffLines lines={h.lines} start={h.newStart} highlight={isLuau(diff.path)} />
        </section>
      {/each}
    {/if}
  </div>
{/if}

<style>
  .pane { flex: 1; min-width: 0; overflow: auto; padding: 0 24px 24px 16px; display: flex; flex-direction: column; gap: 12px; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 12px; height: 32px; flex: none; }
  .path { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 12.5px/20px var(--font-code); color: var(--t1); }
  .note { margin: 0; font-size: 13px; color: var(--t3); }
  .hunk { flex: none; border-radius: var(--r-card); background: var(--well); box-shadow: inset 0 0 0 1px var(--hair); overflow: hidden; }
  .bar { display: flex; align-items: center; justify-content: space-between; height: 40px; padding: 0 4px 0 12px; }
  .line { font: 12px/16px var(--font-code); color: var(--t3); }
</style>

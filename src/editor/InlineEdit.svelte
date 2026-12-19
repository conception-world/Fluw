<script lang="ts">
  import { tick } from 'svelte'
  import Button from '../ui/Button.svelte'
  import Activity from '../chat/Activity.svelte'
  import type { Inline } from './inline.svelte'

  let { inline }: { inline: Inline } = $props()

  let field = $state<HTMLInputElement>()

  $effect(() => {
    if (inline.phase === 'ask') void tick().then(() => field?.focus())
  })

  function key(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault()
      void inline.send()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      inline.close(true)
    }
  }
</script>

{#if inline.phase !== 'idle'}
  <div class="box" class:review={inline.phase === 'review'} style:top={inline.phase === 'review' ? null : `${inline.top}px`} role="dialog" aria-label="Edit with AI">
    {#if inline.phase === 'ask'}
      <input bind:this={field} bind:value={inline.prompt} onkeydown={key} placeholder="Describe the change" aria-label="Describe the change" spellcheck="false" />
      <Button variant="primary" keys="Enter" disabled={!inline.prompt.trim()} onclick={() => void inline.send()}>Send</Button>
    {:else if inline.phase === 'busy'}
      <div class="status"><Activity text="Editing" since={inline.since} /></div>
      <Button onclick={() => inline.stop()}>Stop</Button>
    {:else}
      <div class="status">{inline.blocks === 1 ? '1 change' : `${inline.blocks} changes`}</div>
      <Button variant="ghost" keys="Escape" onclick={() => inline.reject()}>Reject</Button>
      <Button variant="primary" keys="Tab" onclick={() => inline.accept()}>Accept</Button>
    {/if}
  </div>
{/if}

<style>
  .box { position: absolute; z-index: 6; left: 56px; right: 24px; max-width: 560px; display: flex; align-items: center; gap: 8px; padding: 6px; background: var(--raised); border-radius: var(--r-card); box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .35); }
  .box.review { bottom: 16px; }
  input { flex: 1; min-width: 0; height: 32px; padding: 0 8px; background: transparent; color: var(--t1); font: 13px var(--font-ui); }
  input::placeholder { color: var(--t3); }
  .status { flex: 1; padding-left: 8px; font-size: 13px; color: var(--t2); }
  :global(.fluw-inline-del) { background: color-mix(in srgb, var(--bad) 14%, transparent); }
  :global(.fluw-inline-add) { background: color-mix(in srgb, var(--good) 14%, transparent); }
  :global(.fluw-inline-row) { white-space: pre; }
</style>

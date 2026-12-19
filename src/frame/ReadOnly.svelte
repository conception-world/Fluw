<script lang="ts">
  import Lock from '@lucide/svelte/icons/lock'
  import Save from '@lucide/svelte/icons/save'
  import Button from '../ui/Button.svelte'

  let { onsaveas }: { onsaveas: (() => void) | null } = $props()
</script>

<div class="banner" role="status">
  <Lock size={14} strokeWidth={1.5} />
  <span>This folder is read-only. Edits can't be saved.</span>
  {#if onsaveas}<Button variant="secondary" icon={Save} onclick={onsaveas}>Save as…</Button>{/if}
</div>

<style>
  .banner { flex: none; display: flex; align-items: center; gap: 10px; min-height: 36px; padding: 2px 6px 2px 12px; background: var(--raised); color: var(--t2); font-size: 12.5px; }
  .banner :global(svg) { flex: none; }
  span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>

<script lang="ts">
  import Button from '../ui/Button.svelte'

  let { onreload, onkeep }: { onreload: () => void; onkeep: () => void } = $props()
</script>

<div class="bar" role="status">
  <span>This file changed on disk</span>
  <Button variant="ghost" onclick={onreload}>Reload</Button>
  <Button variant="ghost" onclick={onkeep}>Keep mine</Button>
</div>

<style>
  .bar { flex: none; display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 12px; background: var(--raised); color: var(--t2); font: 13px/20px var(--font-ui); }
  span { flex: 1; min-width: 0; }
</style>

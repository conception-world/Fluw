<script lang="ts">
  import { conv } from './state.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const lines = $derived(conv.raw.slice(-500).map((l) => JSON.stringify(l)))
</script>

<div class="raw">
  <div class="bar"><button type="button" class="close" onclick={onclose}>Close raw view</button></div>
  {#each lines as line}
    <div class="line">{line}</div>
  {/each}
</div>

<style>
  .raw { padding: 8px 24px 24px; font: 12px/20px var(--font-code); color: var(--t2); }
  .bar { position: sticky; top: 0; padding: 8px 0; margin-top: -8px; background: var(--surface); }
  .close { height: 28px; padding: 0 12px; border-radius: var(--r-ctl); background: var(--raised); color: var(--t1); font: 13px/20px var(--font-ui); transition: background-color var(--fast) var(--ease); }
  .close:hover { background: var(--fill); }
  .line { overflow-wrap: anywhere; white-space: pre-wrap; }
</style>

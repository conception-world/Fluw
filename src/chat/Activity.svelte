<script lang="ts">
  import { onMount } from 'svelte'
  import { elapsed } from './view'

  let { text, since }: { text: string; since: number | null } = $props()

  const mounted = Date.now()
  const started = $derived(since ?? mounted)
  let now = $state(Date.now())

  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(timer)
  })
</script>

<div class="working">
  <span class="dot"></span>{text}<span class="time">{elapsed(now - started)}</span>
</div>

<style>
  .working { display: flex; align-items: center; gap: 8px; font: 12px/16px var(--font-code); color: var(--t3); font-variant-numeric: tabular-nums; }
  .dot { width: 6px; height: 6px; border-radius: 50%; flex: none; background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
</style>

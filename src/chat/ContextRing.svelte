<script lang="ts">
  import { tip } from '../ui/tip'
  import { contextLevel, contextTip } from './composer'

  let { tokens, window, share }: { tokens: number; window: number; share: number } = $props()

  const R = 7
  const LENGTH = 2 * Math.PI * R
</script>

<span class="ring {contextLevel(share)}" role="img" aria-label={contextTip(tokens, window)} use:tip={contextTip(tokens, window)}>
  <svg width="18" height="18" viewBox="0 0 18 18">
    <circle class="track" cx="9" cy="9" r={R} />
    <circle class="arc" cx="9" cy="9" r={R} stroke-dasharray={LENGTH} stroke-dashoffset={LENGTH * (1 - share)} />
  </svg>
</span>

<style>
  .ring { width: 28px; height: 28px; display: grid; place-items: center; }
  svg { transform: rotate(-90deg); }
  circle { fill: none; stroke-width: 2; }
  .track { stroke: var(--fill); }
  .arc { stroke: var(--acc-t); stroke-linecap: round; transition: stroke-dashoffset .3s var(--ease); }
  .warn .arc { stroke: var(--warn); }
  .bad .arc { stroke: var(--bad); }
</style>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tip } from './tip'

  let { label, pressed, onclick, disabled = false, children }: { label: string; pressed: boolean; onclick: () => void; disabled?: boolean; children: Snippet } = $props()
</script>

<button class="toggle" aria-label={label} aria-pressed={pressed} {disabled} use:tip={{ text: label }} {onclick}>{@render children()}</button>

<style>
  .toggle { flex: none; min-width: 22px; height: 22px; padding: 0 4px; margin-right: 3px; border-radius: var(--r-key); color: var(--t3); font: 11px var(--font-code); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .toggle:hover { color: var(--t1); }
  .toggle:disabled { opacity: .5; }
  .toggle[aria-pressed='true'] { background: var(--acc); color: var(--on-acc); }
</style>

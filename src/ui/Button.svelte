<script lang="ts">
  import type { Snippet } from 'svelte'
  import { keyLabel } from '../lib/keys'
  import { hintKeys } from '../lib/commands.svelte'
  import { tip } from './tip'
  import type { IconComponent } from './types'

  let {
    variant = 'secondary',
    icon,
    keys,
    disabled = false,
    hint,
    onclick,
    children,
  }: {
    variant?: 'primary' | 'secondary' | 'ghost'
    icon?: IconComponent
    keys?: string
    disabled?: boolean
    hint?: string
    onclick?: (e: MouseEvent) => void
    children: Snippet
  } = $props()

  const shown = $derived(hintKeys(keys))
</script>

<button class="btn {variant}" {disabled} {onclick} use:tip={{ text: disabled && hint ? hint : '' }}>
  {#if icon}
    {@const Icon = icon}
    <Icon size={16} strokeWidth={1.5} />
  {/if}
  {@render children()}
  {#if shown}<kbd>{keyLabel(shown)}</kbd>{/if}
</button>

<style>
  .btn {
    flex: none;
    height: 32px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border-radius: var(--r-ctl);
    font-size: 13px;
    white-space: nowrap;
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease), transform 120ms var(--ease);
  }
  .btn:active:not(:disabled) { transform: scale(.97); }
  .primary { background: var(--acc); color: var(--on-acc); }
  .primary:hover:not(:disabled) { background: var(--acc-hover); }
  .primary kbd { background: rgb(255 255 255 / .16); color: rgb(255 255 255 / .85); }
  .secondary { background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair); }
  .secondary:hover:not(:disabled) { background: var(--fill); }
  .ghost { color: var(--t2); }
  .ghost:hover:not(:disabled) { background: var(--raised); color: var(--t1); }
</style>

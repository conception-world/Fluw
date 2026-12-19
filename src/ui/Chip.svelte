<script lang="ts">
  import { ChevronDown } from '@lucide/svelte'
  import type { Snippet } from 'svelte'
  import type { IconComponent } from './types'

  let {
    icon,
    menu = false,
    active = false,
    onclick,
    children,
  }: { icon?: IconComponent; menu?: boolean; active?: boolean; onclick?: (e: MouseEvent) => void; children: Snippet } = $props()
</script>

<button class="chip" class:active aria-pressed={active || undefined} aria-haspopup={menu ? 'menu' : undefined} {onclick}>
  {#if icon}
    {@const Icon = icon}
    <Icon size={14} strokeWidth={1.5} />
  {/if}
  {@render children()}
  {#if menu}<ChevronDown size={14} strokeWidth={1.5} />{/if}
</button>

<style>
  .chip {
    height: 28px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    font-size: 12px;
    color: var(--t2);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .chip:hover { background: var(--fill); color: var(--t1); }
  .chip.active { background: var(--fill); color: var(--t1); }
  .chip :global(svg) { color: var(--t3); }
</style>

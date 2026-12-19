<script lang="ts">
  import { ChevronDown } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'

  let { label, text, items }: { label: string; text: string; items: MenuItem[] } = $props()

  let at = $state<{ x: number; y: number; anchor: number } | null>(null)

  function open(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    at = { x: box.left, y: box.bottom + 4, anchor: box.height + 8 }
  }
</script>

<button class="sel" aria-haspopup="menu" aria-label="{label}: {text}" title={text} onclick={open}><span>{text}</span><ChevronDown size={16} strokeWidth={1.5} /></button>
{#if at}<Menu {items} x={at.x} y={at.y} anchor={at.anchor} {label} onclose={() => (at = null)} />{/if}

<style>
  .sel { flex: none; max-width: 50%; height: 28px; display: inline-flex; align-items: center; gap: 6px; padding: 0 8px 0 10px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: inherit; cursor: pointer; box-shadow: inset 0 0 0 1px var(--hair); }
  .sel span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sel :global(svg) { flex: none; color: var(--t3); }
</style>

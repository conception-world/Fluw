<script lang="ts">
  import { tick } from 'svelte'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'
  import { toast } from '../ui/toast.svelte'
  import { yeet } from './yeet.svelte'

  let scroller = $state<HTMLDivElement>()
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  $effect(() => {
    yeet.log.length
    void tick().then(() => scroller && (scroller.scrollTop = scroller.scrollHeight))
  })

  function openMenu(e: MouseEvent) {
    e.preventDefault()
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'Copy', disabled: yeet.log.length === 0, run: () => void navigator.clipboard.writeText(yeet.log.join('\n')).then(() => toast('Log copied'), (err) => toast(String(err))) },
        { label: 'Clear', disabled: yeet.log.length === 0, run: () => (yeet.log = []) },
      ],
    }
  }
</script>

<div class="log" bind:this={scroller} role="log" aria-label="Yeet log" tabindex="-1" oncontextmenu={openMenu}>
  {#each yeet.log as line, i (i)}
    <div class="line">{line}</div>
  {:else}
    <div class="empty">No Yeet output yet</div>
  {/each}
</div>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Yeet log actions" onclose={() => (menu = null)} />
{/if}

<style>
  .log { flex: 1; min-height: 0; overflow: auto; padding: 4px 12px 8px; font: 12px/20px var(--font-code); color: var(--t2); user-select: text; outline: none; }
  .line { white-space: pre-wrap; word-break: break-word; }
  .empty { color: var(--t3); font: 13px/20px var(--font-ui); }
</style>

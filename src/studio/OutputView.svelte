<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { AlertTriangle } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { tip } from '../ui/tip'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { frame } from '../frame/layout.svelte'
  import { fail } from '../git/fail'
  import { baseName } from '../editor/tabs'
  import { openFile } from '../editor/editors.svelte'
  import { startYeet } from '../yeet/yeet.svelte'
  import { placeItems } from './studio.svelte'
  import { mainSpot, type ErrorEntry } from './output'
  import { askFix, studioOut } from './output.svelte'

  let scroller = $state<HTMLElement>()
  let visible = $state(document.visibilityState === 'visible')
  let menu = $state<{ x: number; y: number; entry: ErrorEntry; row: HTMLElement } | null>(null)
  const shown = $derived(visible && frame.effective.panel.mode !== 'hidden')
  const view = $derived(studioOut.state)
  const errors = $derived(studioOut.rows.filter((r) => r.kind === 'error').length)
  const unlinked = $derived(view?.kind === 'ready' && errors > 0 && !studioOut.index)

  $effect(() => {
    studioOut.watch(shown)
    return () => studioOut.watch(false)
  })

  onMount(() => {
    const sync = () => (visible = document.visibilityState === 'visible')
    document.addEventListener('visibilitychange', sync)
    return () => document.removeEventListener('visibilitychange', sync)
  })

  $effect.pre(() => {
    void studioOut.rows
    const el = scroller
    if (!el) return
    const stick = el.scrollHeight - el.scrollTop - el.clientHeight < 24
    void tick().then(() => {
      if (stick) el.scrollTop = el.scrollHeight
    })
  })

  function openSpot(entry: ErrorEntry) {
    const spot = mainSpot(entry)
    if (spot?.file) void openFile(spot.file, spot.line).catch(fail)
    else toast(studioOut.index ? "This script isn't in the project" : "Without sourcemap.json, Fluw can't tell which file to open")
  }

  function openMenu(e: MouseEvent, entry: ErrorEntry) {
    e.preventDefault()
    const row = e.currentTarget as HTMLElement
    const rect = row.getBoundingClientRect()
    const pointer = e.clientX || e.clientY
    menu = { x: pointer ? e.clientX : rect.left + 16, y: pointer ? e.clientY : rect.bottom, entry, row }
  }

  function items(entry: ErrorEntry): MenuItem[] {
    const spot = mainSpot(entry)
    return [
      { label: 'Ask for a fix', keys: 'Mod+L', run: () => askFix(entry) },
      { label: spot?.file ? `Open ${baseName(spot.file)}:${spot.line}` : 'Open file', disabled: !spot, run: () => openSpot(entry) },
      { separator: true },
      { label: 'Copy error', run: () => void navigator.clipboard.writeText(entry.raw).catch((err) => toast(String(err))) },
    ]
  }

  let linking = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  async function link(el: HTMLElement) {
    const r = el.getBoundingClientRect()
    try {
      linking = { x: r.left, y: r.bottom + 4, items: await placeItems() }
    } catch (e) {
      toast(String(e))
    }
  }

  function closeMenu() {
    const row = menu?.row
    menu = null
    if (row?.isConnected) row.querySelector<HTMLElement>('.head')?.focus()
  }
</script>

<div class="output" role="log" aria-label="Studio Output" bind:this={scroller}>
  {#if !view}
    <p class="empty">Reading the Studio Output</p>
  {:else if view.kind === 'noPlace'}
    <div class="empty">
      <p>Link a place open in Studio to read its Output</p>
      <div class="pair">
        <Button variant="secondary" onclick={(e: MouseEvent) => void link(e.currentTarget as HTMLElement)}>Link a place</Button>
        <Button variant="ghost" onclick={() => void startYeet()}>Start Yeet</Button>
      </div>
    </div>
  {:else if view.kind === 'noMcp'}
    <p class="empty">Studio MCP not found{view.path ? ` at ${view.path}` : ''}</p>
  {:else if view.kind === 'closed'}
    <div class="empty">
      <p>Open place {view.place} in Studio</p>
      {#if view.others.length}<p class="sub">Studio has other places open: {view.others.join(', ')}</p>{/if}
    </div>
  {:else if view.kind === 'failed'}
    <p class="empty">{view.message}</p>
  {:else if studioOut.rows.length === 0}
    <p class="empty">The Output is empty</p>
  {:else}
    {#if unlinked}<p class="note" role="status">No sourcemap.json, so errors don't link to files</p>{/if}
    <ol aria-label="Output lines">
      {#each studioOut.rows as row, i (i)}
        {#if row.kind === 'line'}
          <li class="line" class:warn={row.warn}>{row.text}</li>
        {:else}
          {@const spot = mainSpot(row)}
          <li class="error" data-error={i} oncontextmenu={(e) => openMenu(e, row)}>
            <button class="head" onclick={() => openSpot(row)}>
              <span class="mark"><AlertTriangle size={14} strokeWidth={1.5} /></span>
              <span class="msg">{row.message}</span>
              {#if row.count > 1}<span class="count" aria-label="repeated {row.count} times">×{row.count}</span>{/if}
              <span class="where" class:off={!spot}>{spot?.file ? `${baseName(spot.file)}:${spot.line}` : 'Studio only'}</span>
            </button>
            <button class="fix" use:tip={{ text: 'Ask for a fix', keys: 'Mod+L' }} onclick={() => askFix(row)}>Ask for a fix</button>
            {#if row.raw.includes('\n')}<pre class="stack">{row.raw.slice(row.raw.indexOf('\n') + 1)}</pre>{/if}
          </li>
        {/if}
      {/each}
    </ol>
  {/if}
</div>

{#if menu}
  <Menu items={items(menu.entry)} x={menu.x} y={menu.y} label="Error actions" onclose={closeMenu} />
{/if}

{#if linking}
  <Menu items={linking.items} x={linking.x} y={linking.y} label="Link a place" onclose={() => (linking = null)} />
{/if}

<style>
  .output { flex: 1; min-height: 0; overflow: auto; padding: 4px 12px 8px; font: 12px/20px var(--font-code); color: var(--t2); user-select: text; }
  ol { list-style: none; margin: 0; padding: 0; }
  .line { white-space: pre-wrap; word-break: break-word; }
  .line.warn { color: var(--warn); }
  .error { display: grid; grid-template-columns: 1fr auto; gap: 0 8px; margin: 4px 0; padding: 4px 8px; border-radius: var(--r-ctl); background: color-mix(in srgb, var(--bad) 10%, transparent); }
  .head { display: flex; align-items: baseline; gap: 8px; min-width: 0; padding: 0; border: 0; background: none; color: var(--bad); font: inherit; text-align: left; cursor: pointer; outline: none; }
  .head:focus-visible { box-shadow: 0 0 0 1px var(--acc); border-radius: var(--r-key); }
  .mark { display: inline-flex; align-self: center; flex: none; }
  .msg { flex: 1; white-space: pre-wrap; word-break: break-word; }
  .count { color: var(--t3); }
  .where { flex: none; color: var(--acc-t); text-decoration: underline; white-space: nowrap; }
  .where.off { color: var(--t3); text-decoration: none; }
  .fix { align-self: start; height: 20px; padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 12px/20px var(--font-ui); opacity: 0; transition: opacity var(--fast) var(--ease); }
  .error:hover .fix, .error:focus-within .fix { opacity: 1; }
  .fix:hover { background: var(--fill-hover); }
  .stack { grid-column: 1 / -1; margin: 0; white-space: pre-wrap; word-break: break-word; color: var(--t3); font: inherit; }
  .note { margin: 0 0 4px; color: var(--t3); font: 13px/20px var(--font-ui); }
  .empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; height: 100%; margin: 0; color: var(--t3); font: 13px/20px var(--font-ui); text-align: center; }
  .empty p { margin: 0; }
  .sub { color: var(--t3); }
  .pair { display: flex; gap: 8px; }
</style>

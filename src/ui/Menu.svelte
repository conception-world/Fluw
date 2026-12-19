<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { keyLabel } from '../lib/keys'
  import { hintKeys } from '../lib/commands.svelte'
  import { Check } from '@lucide/svelte'
  import { tip } from './tip'
  import { hasChecks, place, step, usable, type Align, type MenuItem } from '../lib/menu'

  let { items, x, y, label, align = 'start', anchor = 0, onclose }: { items: MenuItem[]; x: number; y: number; label: string; align?: Align; anchor?: number; onclose: () => void } = $props()

  let el = $state<HTMLDivElement>()
  let active = $state(-1)
  const checks = $derived(hasChecks(items))
  let pos = $state<{ x: number; y: number } | null>(null)

  $effect(() => {
    void active
    el?.querySelector('button.active')?.scrollIntoView({ block: 'nearest' })
  })

  $effect(() => {
    void items
    active = -1
    const r = el!.getBoundingClientRect()
    pos = place(x, y, r.width, r.height, innerWidth, innerHeight, 8, align, anchor)
  })

  onMount(() => {
    void tick().then(() => el?.focus())
    const away = (e: PointerEvent) => {
      if (!el!.contains(e.target as Node)) onclose()
    }
    addEventListener('pointerdown', away, true)
    addEventListener('blur', onclose)
    return () => {
      removeEventListener('pointerdown', away, true)
      removeEventListener('blur', onclose)
    }
  })

  function titleCut(button: HTMLElement) {
    for (const span of button.querySelectorAll<HTMLElement>('.label, .hint')) span.title = span.scrollWidth > span.clientWidth ? (span.textContent ?? '') : ''
  }

  function run(i: number) {
    const item = items[i]
    if (!item || !usable(item) || 'separator' in item) return
    onclose()
    item.run()
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') active = step(items, active, 1)
    else if (e.key === 'ArrowUp') active = step(items, active === -1 ? 0 : active, -1)
    else if (e.key === 'Enter' || e.key === ' ') run(active)
    else if (e.key === 'Escape') onclose()
    else return
    e.preventDefault()
  }
</script>

<div
  bind:this={el}
  class="menu"
  role="menu"
  aria-label={label}
  tabindex="-1"
  style:left="{pos?.x ?? x}px"
  style:top="{pos?.y ?? y}px"
  style:visibility={pos ? 'visible' : 'hidden'}
  {onkeydown}
>
  {#each items as item, i}
    {#if 'separator' in item}
      <div class="sep" role="separator"></div>
    {:else}
      {#if item.disabled && item.hint}
        <span class="wrap" use:tip={item.hint}>{@render row(item, i)}</span>
      {:else}
        {@render row(item, i)}
      {/if}
    {/if}
  {/each}
</div>

{#snippet row(item: Extract<MenuItem, { label: string }>, i: number)}
  <button
    role="menuitem"
    class:active={i === active}
    disabled={item.disabled}
    onpointerenter={(e) => {
      active = i
      titleCut(e.currentTarget)
    }}
    onclick={() => run(i)}
  >
    {#if checks}<span class="mark">{#if item.checked}<Check size={16} strokeWidth={1.5} />{/if}</span>{/if}
    <span class="label">{item.label}</span>
    {#if item.hint && !item.disabled}<span class="hint">{item.hint}</span>{/if}
    {#if hintKeys(item.keys)}<kbd>{keyLabel(hintKeys(item.keys)!)}</kbd>{/if}
  </button>
{/snippet}

<style>
  .wrap { display: block; }
  .menu {
    position: fixed;
    z-index: 50;
    width: max-content;
    min-width: 200px;
    max-width: min(420px, calc(100vw - 16px));
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 4px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    outline: none;
    animation: menu-in var(--menu) var(--ease);
  }
  @keyframes menu-in { from { opacity: 0; transform: translateY(-4px); } }
  button {
    width: 100%;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 0 12px;
    border-radius: var(--r-ctl);
    color: var(--t1);
    text-align: left;
  }
  button.active { background: var(--fill); }
  .mark { width: 16px; flex: none; display: grid; place-items: center; margin-right: -12px; }
  .label { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--t3); }
  kbd { flex: none; background: none; color: var(--t3); padding: 0; }
  .sep { height: 8px; }
</style>

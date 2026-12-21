<script lang="ts">
  import { tick } from 'svelte'
  import { Minus, Plus, Terminal as TerminalIcon, X } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import YeetLog from '../yeet/YeetLog.svelte'
  import OutputView from '../studio/OutputView.svelte'
  import { PINNED_NAMES, addTerminal, closePinned, closeTerminal, panelEmpty, renameTerminal, terms, type PinnedId } from './terminals.svelte'
  import { frame, setLayout } from '../frame/layout.svelte'
  import { minimizePanel } from '../lib/layout'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'

  let renaming = $state<string | null>(null)
  let draft = $state('')
  const min = $derived(frame.effective.panel.mode === 'strip')
  const autoMin = $derived(min && !frame.layout.panelMin)
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  $effect(() => {
    if (frame.layout.panel && panelEmpty()) addTerminal()
  })

  function close(id: string) {
    closeTerminal(id)
    if (panelEmpty()) setLayout({ ...frame.layout, panel: false }, { now: true })
  }

  function closeFixed(id: PinnedId) {
    closePinned(id)
    if (panelEmpty()) setLayout({ ...frame.layout, panel: false }, { now: true })
  }

  async function startRename(id: string, name: string) {
    renaming = id
    draft = name
    await tick()
    const input = document.querySelector<HTMLInputElement>('.rename')
    input?.focus()
    input?.select()
  }

  function openMenu(e: MouseEvent, id: string, name: string) {
    e.preventDefault()
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'Rename', run: () => void startRename(id, name) },
        { label: 'Close', run: () => close(id) },
      ],
    }
  }

  function openFixedMenu(e: MouseEvent, id: PinnedId) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, items: [{ label: 'Close', run: () => closeFixed(id) }] }
  }

  $effect(() => {
    void terms.active
    void tick().then(() => document.querySelector('.strip .tab.on')?.scrollIntoView({ inline: 'nearest', block: 'nearest' }))
  })

  function wheel(e: WheelEvent) {
    const box = e.currentTarget as HTMLElement
    if (e.deltaY && !e.deltaX && box.scrollWidth > box.clientWidth) box.scrollLeft += e.deltaY
  }

  function finishRename(save: boolean) {
    if (renaming === null) return
    if (save) renameTerminal(renaming, draft)
    renaming = null
  }
</script>

<div class="panel">
  <div class="strip" class:min role="tablist" aria-label="Terminals">
    {#if min}<span class="label"><TerminalIcon size={14} strokeWidth={1.5} />Terminal<span class="sub">· minimized</span></span>{/if}
    <div class="tabs" onwheel={wheel}>
    {#each terms.pinned as id (id)}
      <div class="tab" class:on={id === terms.active} role="tab" tabindex="0" aria-selected={id === terms.active} onclick={() => (terms.active = id)} oncontextmenu={(e) => openFixedMenu(e, id)} onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (terms.active = id)}>
        <span class="name" title={PINNED_NAMES[id]}>{PINNED_NAMES[id]}</span>
        <button class="x" aria-label="Close {PINNED_NAMES[id]}" onclick={(e) => { e.stopPropagation(); closeFixed(id) }}><X size={14} strokeWidth={1.5} /></button>
      </div>
    {/each}
    {#each terms.tabs as tab (tab.id)}
      <div class="tab" class:on={tab.id === terms.active} role="tab" tabindex="0" aria-selected={tab.id === terms.active} onclick={() => (terms.active = tab.id)} ondblclick={() => startRename(tab.id, tab.name)} oncontextmenu={(e) => openMenu(e, tab.id, tab.name)} onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (terms.active = tab.id)}>
        {#if renaming === tab.id}
          <input
            class="rename"
            bind:value={draft}
            aria-label="Terminal name"
            spellcheck="false"
            onblur={() => finishRename(true)}
            onclick={(e) => e.stopPropagation()}
            ondblclick={(e) => e.stopPropagation()}
            onkeydown={(e) => {
              e.stopPropagation()
              if (e.key === 'Enter') finishRename(true)
              else if (e.key === 'Escape') finishRename(false)
            }}
          />
        {:else}
          <span class="name" title={tab.name}>{tab.name}</span>
        {/if}
        <button class="x" aria-label="Close {tab.name}" onclick={(e) => { e.stopPropagation(); close(tab.id) }}><X size={14} strokeWidth={1.5} /></button>
      </div>
    {/each}
    </div>
    {#if !min}<IconButton icon={Plus} label="New terminal" keys="Mod+Shift+`" size={28} onclick={addTerminal} />{/if}
    {#if !autoMin}<IconButton icon={Minus} label={min ? 'Restore' : 'Minimize'} size={28} onclick={() => setLayout(minimizePanel(frame.layout), { now: true })} />{/if}
    <IconButton icon={X} label="Close" keys="Mod+J" size={28} onclick={() => setLayout({ ...frame.layout, panel: false, panelMin: false }, { now: true })} />
  </div>
  {#if !min && terms.active === 'yeet'}
    <YeetLog />
  {:else if !min && terms.active === 'output'}
    <OutputView />
  {/if}
  {#each terms.tabs as tab (tab.id)}
    {#await import('./TerminalView.svelte') then { default: TerminalView }}<TerminalView {tab} visible={tab.id === terms.active && frame.effective.panel.mode === 'docked'} />{/await}
  {/each}
</div>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Terminal tab actions" onclose={() => (menu = null)} />
{/if}

<style>
  .panel { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  .strip { height: 32px; flex: none; display: flex; align-items: center; gap: 2px; overflow: hidden; white-space: nowrap; }
  .strip > :global(button) { flex: none; }
  .tabs { flex: 1; min-width: 0; display: flex; align-items: center; gap: 2px; overflow-x: auto; scrollbar-width: none; }
  .tabs:hover { scrollbar-width: thin; }
  .strip.min .tab { display: none; }
  .label { flex: none; display: flex; align-items: center; gap: 8px; padding-left: 8px; font: 12px/16px var(--font-ui); color: var(--t2); }
  .sub { color: var(--t3); }
  .tab { flex: none; max-width: 200px; display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 6px 0 12px; border-radius: var(--r-ctl); color: var(--t2); font: 13px/20px var(--font-ui); cursor: default; white-space: nowrap; outline: none; transition: background-color var(--fast) var(--ease); }
  .tab:hover { background: var(--fill-hover); }
  .tab.on { background: var(--fill); color: var(--t1); }
  .tab:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .rename { width: 112px; height: 22px; padding: 0 4px; border-radius: var(--r-key); background: var(--well); color: var(--t1); font: inherit; outline: none; box-shadow: inset 0 0 0 1px var(--acc); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .x { flex: none; display: grid; place-items: center; width: 20px; height: 20px; border: 0; border-radius: var(--r-key); background: none; color: var(--t3); cursor: pointer; }
  .x:hover { background: var(--hair); color: var(--t1); }
</style>

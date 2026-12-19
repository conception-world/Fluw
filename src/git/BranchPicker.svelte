<script lang="ts">
  import { onMount } from 'svelte'
  import { Check, GitBranch, Plus } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import { place, type MenuItem } from '../lib/menu'
  import { createBranch, git, switchTo } from './git.svelte'
  import { repoBranches, type Branch } from './ipc'
  import { filterBranches } from './model'

  let { anchor, onclose }: { anchor: HTMLElement; onclose: () => void } = $props()

  let box = $state<HTMLDivElement>()
  let input = $state<HTMLInputElement>()
  let list = $state<Branch[]>([])
  let query = $state('')
  let active = $state(0)
  let menu = $state<{ x: number; y: number; branch: Branch } | null>(null)

  const found = $derived(filterBranches(list, query))
  const rows = $derived<({ kind: 'branch'; branch: Branch } | { kind: 'create'; name: string })[]>([
    ...found.branches.map((branch) => ({ kind: 'branch' as const, branch })),
    ...(found.create ? [{ kind: 'create' as const, name: found.create }] : []),
  ])
  const firstRemote = $derived(found.branches.findIndex((b) => b.remote))
  const rect = $derived(anchor.getBoundingClientRect())
  const width = $derived(Math.min(280, innerWidth - 16))
  const spot = $derived(place(rect.left, rect.bottom + 4, width, Math.min(360, innerHeight - 16), innerWidth, innerHeight, 8, 'start', rect.height + 8))
  const room = $derived(Math.max(120, innerHeight - spot.y - 8))

  onMount(() => {
    input?.focus()
    repoBranches().then(
      (branches) => (list = branches),
      (e) => toast(String(e)),
    )
    const away = (e: PointerEvent) => {
      if (!menu && !box?.contains(e.target as Node)) onclose()
    }
    addEventListener('pointerdown', away, true)
    return () => removeEventListener('pointerdown', away, true)
  })

  $effect(() => {
    void query
    active = 0
  })

  function pick(i: number) {
    const row = rows[i]
    if (!row) return
    onclose()
    if (row.kind === 'create') void createBranch(row.name)
    else if (!row.branch.current) void switchTo(row.branch.name)
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose()
    else if (e.key === 'Enter') pick(active)
    else if (e.key === 'ArrowDown' && rows.length) active = (active + 1) % rows.length
    else if (e.key === 'ArrowUp' && rows.length) active = (active - 1 + rows.length) % rows.length
    else return
    e.preventDefault()
  }

  function items(b: Branch): MenuItem[] {
    return [
      { label: 'Switch to branch', disabled: b.current || git.busy, run: () => void switchTo(b.name) },
      { label: 'Copy branch name', run: () => void navigator.clipboard.writeText(b.name).catch((e) => toast(String(e))) },
    ]
  }

  function menuAt(e: MouseEvent, branch: Branch) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, branch }
  }
</script>

<div class="picker" bind:this={box} role="dialog" aria-label="Branches" style:left="{spot.x}px" style:top="{spot.y}px" style:width="{width}px" style:max-height="{Math.min(360, room)}px">
  <input bind:this={input} bind:value={query} placeholder="Search or create a branch" aria-label="Search branches" spellcheck="false" onkeydown={keydown} />
  <ul role="listbox" aria-label="Branches">
    {#each rows as row, i (row.kind === 'create' ? '+' + row.name : row.branch.name)}
      {#if row.kind === 'branch' && i === firstRemote && i > 0}<li class="sep" role="separator"></li>{/if}
      <li role="option" aria-selected={i === active}>
        {#if row.kind === 'create'}
          <button class:active={i === active} onpointerenter={() => (active = i)} onclick={() => pick(i)}>
            <Plus size={16} strokeWidth={1.5} />
            <span class="name">Create branch "{row.name}"</span>
          </button>
        {:else}
          <button class:active={i === active} onpointerenter={() => (active = i)} onclick={() => pick(i)} oncontextmenu={(e) => menuAt(e, row.branch)}>
            {#if row.branch.current}<Check size={16} strokeWidth={1.5} />{:else}<GitBranch size={16} strokeWidth={1.5} />{/if}
            <span class="name" title={row.branch.name}>{row.branch.name}</span>
            {#if row.branch.remote}<span class="tag">remote</span>{/if}
          </button>
        {/if}
      </li>
    {:else}
      <li class="none">No branches</li>
    {/each}
  </ul>
</div>

{#if menu}
  <Menu items={items(menu.branch)} x={menu.x} y={menu.y} label="Branch actions" onclose={() => (menu = null)} />
{/if}

<style>
  .picker { position: fixed; z-index: 40; display: flex; flex-direction: column; gap: 4px; padding: 4px; border-radius: var(--r-card); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4); }
  input { height: 32px; padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px var(--font-ui); outline: none; }
  input:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  ul { flex: 1; min-height: 0; overflow-y: auto; margin: 0; padding: 0; list-style: none; }
  button { width: 100%; height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 8px; border-radius: var(--r-ctl); color: var(--t1); font-size: 13px; text-align: left; }
  button.active { background: var(--fill); }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tag { flex: none; font: 11px var(--font-code); color: var(--t3); }
  .sep { height: 8px; }
  .none { padding: 8px; color: var(--t3); font-size: 13px; }
</style>

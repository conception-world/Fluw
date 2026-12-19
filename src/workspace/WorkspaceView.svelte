<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { ChevronDown, ChevronRight, Plus, Search, X } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import NameField from '../files/NameField.svelte'
  import { confirm } from '../ui/confirm.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { ask } from '../chat/state.svelte'
  import { absolutePath } from '../files/fs'
  import { hasDirtyUnder, openFile, removePath } from '../editor/editors.svelte'
  import { spaceMove, spaceNew, spaceRename, spaceSearch, spaceTrash } from './ipc'
  import { openNoteAt } from './note/reveal.svelte'
  import { plainLine } from './note/links'
  import { watchVaultIndex } from './note/index.svelte'
  import { flushUnder } from './views'
  import { TOOLS, type Hit, type Renamed, type SpaceItem, type Tool } from './types'
  import { TOOL_META, canSearchContent, createSpace, dayLabel, fileCount, groupHits, highlight, loadSpace, shownName, space, visibleRows, watchSpace } from './space.svelte'
  import { folderLabel, moveTargets, relocateItem } from './relocate'

  const NEW_LABEL: Record<Tool, string> = { vault: 'New note', notes: 'New page', kanban: 'New board', canvas: 'New canvas' }

  let query = $state('')
  let searching = $state(false)
  let selected = $state<string | null>(null)
  let renaming = $state<string | null>(null)
  let menu = $state<{ x: number; y: number; anchor?: number; items: MenuItem[]; label: string } | null>(null)
  let over = $state<string | null>(null)
  let hits = $state<Hit[]>([])
  let field = $state<HTMLInputElement>()

  const MOVE = 'text/x-fluw-vault'

  const on = $derived(TOOLS.filter((t) => space.info?.tools[t]))
  const off = $derived(space.info?.root ? TOOLS.filter((t) => !space.info?.tools[t]) : [])

  onMount(() => {
    watchVaultIndex()
    return watchSpace()
  })

  $effect(() => {
    const path = space.renameAsk
    if (!path || !space.items.vault.some((i) => i.path === path)) return
    space.renameAsk = null
    closeSearch()
    const parts = path.split('/')
    for (let i = 2; i < parts.length; i++) space.open[parts.slice(0, i).join('/')] = true
    selected = path
    renaming = path
  })

  $effect(() => {
    const ask = space.searchAsk
    if (ask === null) return
    space.searchAsk = null
    searching = true
    query = ask
    void tick().then(() => field?.focus())
  })

  $effect(() => {
    const q = query.trim()
    if (!canSearchContent(q)) return void (hits = [])
    let live = true
    const timer = setTimeout(() => void spaceSearch('vault', q).then((h) => live && (hits = h), fail), 250)
    return () => {
      live = false
      clearTimeout(timer)
    }
  })

  const fail = (e: unknown) => toast(String(e))
  const rel = (path: string) => `Workspace/${path}`
  const copy = (text: string) => void navigator.clipboard.writeText(text).catch(fail)

  function open(item: SpaceItem) {
    selected = item.path
    if (item.dir) space.open[item.path] = !space.open[item.path]
    else void openFile(rel(item.path)).catch(fail)
  }

  async function add(tool: Tool, dir = false) {
    try {
      const path = await spaceNew(tool, dir ? 'New folder' : 'Untitled', dir)
      await loadSpace([tool])
      selected = path
      renaming = path
    } catch (e) {
      fail(e)
    }
  }

  async function relocate(item: SpaceItem, change: () => Promise<Renamed>) {
    const moved = await relocateItem(item.tool, item.path, change)
    if (moved) selected = moved.path
  }

  function rename(item: SpaceItem, name: string) {
    renaming = null
    void relocate(item, () => spaceRename(item.path, name))
  }

  const parentOf = (path: string) => path.slice(0, path.lastIndexOf('/'))

  function move(item: SpaceItem, dir: string) {
    if (parentOf(item.path) === dir) return
    if (dir !== 'Vault') space.open[dir] = true
    void relocate(item, () => spaceMove(item.path, dir))
  }

  function moveMenu(x: number, y: number, item: SpaceItem) {
    const dirs = moveTargets(item.path, space.items.vault.filter((i) => i.dir).map((i) => i.path))
    const items: MenuItem[] = dirs.map((d) => ({ label: folderLabel(d), run: () => move(item, d) }))
    setTimeout(() => (menu = { x, y, items, label: 'Move to' }))
  }

  async function trash(item: SpaceItem) {
    const dirty = hasDirtyUnder(rel(item.path)) ? ' Unsaved changes will be lost' : ''
    if (!(await confirm({ title: 'Move to trash', text: `Move ${shownName(item)} to the trash?${dirty}`, ok: 'Move to trash' }))) return
    try {
      await flushUnder(rel(item.path))
      await spaceTrash(item.path)
      removePath(rel(item.path))
      await loadSpace([item.tool])
    } catch (e) {
      fail(e)
    }
  }

  function itemMenu(e: MouseEvent, item: SpaceItem) {
    e.preventDefault()
    selected = item.path
    const items: MenuItem[] = [
      { label: 'Open', run: () => open(item) },
      { label: 'Rename', run: () => (renaming = item.path) },
      ...(item.tool === 'vault' ? [{ label: 'Move to…', run: () => moveMenu(e.clientX, e.clientY, item) }] : []),
      { separator: true },
      { label: 'Copy path', run: () => copy(absolutePath(rel(item.path))) },
      ...(item.dir ? [] : [{ label: 'Send to chat', run: () => void ask({ file: rel(item.path) }).catch(fail) }]),
      { separator: true },
      { label: 'Move to trash', run: () => void trash(item) },
    ]
    menu = { x: e.clientX, y: e.clientY, items, label: 'Workspace item' }
  }

  function toolMenu(e: MouseEvent, tool: Tool) {
    e.preventDefault()
    const items: MenuItem[] = [{ label: NEW_LABEL[tool], run: () => void add(tool) }]
    if (tool === 'vault') items.push({ label: 'New folder', run: () => void add(tool, true) }, { label: 'Search workspace', run: openSearch })
    menu = { x: e.clientX, y: e.clientY, items, label: TOOL_META[tool].label }
  }

  function addToolMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const items: MenuItem[] = off.map((t) => ({ label: TOOL_META[t].label, run: () => void createSpace([t]).catch(fail) }))
    menu = { x: r.left, y: r.bottom + 4, anchor: r.height + 8, items, label: 'Add tool' }
  }

  function keydown(e: KeyboardEvent, item: SpaceItem) {
    if (e.key === 'Enter') open(item)
    else if (e.key === 'F2') renaming = item.path
    else return
    e.preventDefault()
  }

  function drag(e: DragEvent, item: SpaceItem) {
    if (item.dir || !e.dataTransfer) return e.preventDefault()
    e.dataTransfer.setData('text/x-fluw-space', absolutePath(rel(item.path)))
    if (item.tool === 'vault') e.dataTransfer.setData(MOVE, item.path)
    e.dataTransfer.effectAllowed = item.tool === 'vault' ? 'copyMove' : 'copy'
  }

  const dropDir = (item: SpaceItem | null) => (!item ? 'Vault' : item.dir ? item.path : parentOf(item.path))

  function dragOver(e: DragEvent, item: SpaceItem | null) {
    if (!e.dataTransfer?.types.includes(MOVE)) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'move'
    over = dropDir(item)
  }

  function drop(e: DragEvent, item: SpaceItem | null) {
    const path = e.dataTransfer?.getData(MOVE)
    over = null
    const moving = path && space.items.vault.find((i) => i.path === path)
    if (!moving) return
    e.preventDefault()
    move(moving, dropDir(item))
  }

  function closeSearch() {
    searching = false
    query = ''
  }

  function openSearch() {
    searching = true
    void tick().then(() => field?.focus())
  }

  const byPath = (path: string) => space.items.vault.find((i) => i.path === path)
  const openHit = (h: Hit) => void openNoteAt(rel(h.path), h.line).catch(fail)
</script>

{#snippet row(tool: Tool, item: SpaceItem, depth: number)}
  {#if renaming === item.path}
    <NameField initial={shownName(item)} depth={depth} label="Name" onsubmit={(n) => void rename(item, n)} oncancel={() => (renaming = null)} />
  {:else}
    <div
      class="row"
      class:on={selected === item.path}
      class:drop={item.dir && over === item.path}
      data-pick={item.dir ? undefined : ''}
      role="button"
      tabindex="0"
      draggable={!item.dir}
      style:padding-left="{(tool === 'vault' ? 8 : 30) + depth * 12}px"
      onclick={() => open(item)}
      ondblclick={() => (renaming = item.path)}
      onkeydown={(e) => keydown(e, item)}
      oncontextmenu={(e) => itemMenu(e, item)}
      ondragstart={(e) => drag(e, item)}
      ondragover={(e) => tool === 'vault' && dragOver(e, item)}
      ondragleave={() => (over = null)}
      ondrop={(e) => tool === 'vault' && drop(e, item)}
      ondragend={() => (over = null)}
    >
      {#if tool === 'vault'}
        <span class="chev">
          {#if item.dir}
            {#if space.open[item.path]}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}
          {/if}
        </span>
      {/if}
      <span class="name" title={shownName(item)}>{shownName(item)}</span>
      {#if tool === 'notes'}<span class="x">{dayLabel(item.modified)}</span>{/if}
    </div>
  {/if}
{/snippet}

<div class="head">
  <h2>Workspace</h2>
  {#if space.info?.root || searching}
    <IconButton icon={searching ? X : Search} label={searching ? 'Close search' : 'Search workspace'} size={28} onclick={() => (searching ? closeSearch() : openSearch())} />
  {/if}
</div>
{#if searching}
  <label class="search">
    <Search size={14} strokeWidth={1.5} />
    <input bind:this={field} bind:value={query} placeholder="Search workspace" aria-label="Search workspace" spellcheck="false" onkeydown={(e) => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      closeSearch()
    }} />
  </label>
{/if}

{#if space.info && !space.info.root}
  <p class="none">No workspace in this project yet</p>
  <span class="grow"></span>
{:else}
  <div class="proj">
    {#each on as tool (tool)}
      {@const meta = TOOL_META[tool]}
      {@const Icon = meta.icon}
      {@const rows = visibleRows(space.items[tool], space.open, query)}
      <div
        class="tool"
        class:drop={tool === 'vault' && over === 'Vault'}
        role="group"
        aria-label={meta.label}
        oncontextmenu={(e) => toolMenu(e, tool)}
        ondragover={(e) => tool === 'vault' && dragOver(e, null)}
        ondragleave={() => (over = null)}
        ondrop={(e) => tool === 'vault' && drop(e, null)}
      >
        <Icon size={14} strokeWidth={1.5} />
        <span class="label">{meta.label}</span>
        <span class="n">{fileCount(space.items[tool])}</span>
        <IconButton icon={Plus} label={NEW_LABEL[tool]} size={28} onclick={() => void add(tool)} />
      </div>
      {#if tool === 'vault' && query.trim()}
        {#each groupHits(rows.map((r) => r.item.path), hits) as g (g.path)}
          {@const item = byPath(g.path)}
          {#if item}
            {@render row(tool, item, 0)}
            {#each g.hits as h}
              <button class="hit" data-pick onclick={() => openHit(h)} oncontextmenu={(e) => { e.preventDefault(); menu = { x: e.clientX, y: e.clientY, items: [{ label: 'Open', run: () => openHit(h) }], label: 'Search result' } }}>
                <span>{#each highlight(plainLine(h.text), query) as p}{#if p.on}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
              </button>
            {/each}
          {/if}
        {/each}
      {:else}
        {#each rows as { item, depth } (item.path)}
          {@render row(tool, item, depth)}
        {/each}
      {/if}
    {/each}
    {#if off.length}
      <button class="add" onclick={addToolMenu}><Plus size={14} strokeWidth={1.5} />Add tool</button>
    {/if}
  </div>
{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} anchor={menu.anchor} label={menu.label} onclose={() => (menu = null)} />
{/if}

<style>
  .head { flex: none; display: flex; align-items: center; justify-content: space-between; height: 32px; padding: 0 4px 0 8px; }
  h2 { margin: 0; font: 500 13px/20px var(--font-ui); }
  .search { display: flex; align-items: center; gap: 8px; height: 28px; margin: 0 4px 4px; padding: 0 8px; border-radius: 6px; background: var(--well); box-shadow: inset 0 0 0 1px var(--hair); color: var(--t3); }
  .search:focus-within { box-shadow: inset 0 0 0 1px var(--acc); }
  .search > :global(svg) { flex: none; }
  .search input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: none; color: var(--t1); font: 12px/20px var(--font-ui); outline: none; }
  .search input::placeholder { color: var(--t3); }
  .hit { display: block; width: 100%; padding: 4px 8px 4px 30px; border-radius: var(--r-ctl); color: var(--t3); font: 12px/16px var(--font-ui); text-align: left; transition: background-color var(--fast) var(--ease); }
  .hit span { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .hit:hover, .hit:focus-visible { background: var(--raised); outline: none; }
  .hit mark { border-radius: 2px; background: color-mix(in srgb, var(--warn) 22%, transparent); color: var(--t1); }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { margin: 4px 8px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .grow { flex: 1; }
  .proj { flex: 1; min-height: 0; overflow-y: auto; margin-bottom: 6px; }
  .tool { display: flex; align-items: center; gap: 8px; height: 28px; padding: 0 0 0 8px; color: var(--t2); font-size: 12px; }
  .tool > :global(svg) { flex: none; color: var(--t3); }
  .n { margin-left: auto; font: 12px var(--font-code); font-variant-numeric: tabular-nums; color: var(--t3); }
  .row { display: flex; align-items: center; gap: 8px; height: 28px; padding-right: 8px; border-radius: var(--r-ctl); color: var(--t2); white-space: nowrap; cursor: default; outline: none; transition: background-color var(--fast) var(--ease); }
  .row:hover, .row:focus-visible { background: var(--raised); }
  .row.on { background: var(--raised); color: var(--t1); box-shadow: inset 0 1px 0 rgb(255 255 255 / .06); }
  .row.drop, .tool.drop { background: var(--fill); color: var(--t1); }
  .chev { width: 14px; flex: none; display: grid; place-items: center; color: var(--t3); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .x { margin-left: auto; flex: none; font: 11px var(--font-code); font-variant-numeric: tabular-nums; color: var(--t3); }
  .add { width: 100%; height: 28px; display: flex; align-items: center; gap: 8px; margin-top: 4px; padding: 0 8px; border-radius: var(--r-ctl); color: var(--t3); font: 12px var(--font-ui); background: none; border: 0; cursor: pointer; transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .add:hover { background: var(--raised); color: var(--t2); }
</style>

<script lang="ts">
  import { onMount } from 'svelte'
  import { Plus } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import { confirm } from '../ui/confirm.svelte'
  import { toast } from '../ui/toast.svelte'
  import { access, writeFailure } from '../lib/access.svelte'
  import { arrive, leave, restoreStep, type Kept } from './unsaved.svelte'
  import DiskBar from '../editor/DiskBar.svelte'
  import { stable } from './canvas/model'
  import type { MenuItem } from '../lib/menu'
  import { inTauri } from '../lib/ipc'
  import { absolutePath } from '../files/fs'
  import { openFile } from '../editor/editors.svelte'
  import { baseName } from '../editor/tabs'
  import { ask, chats, newChat } from '../chat/state.svelte'
  import { GONE, boardRead, boardWrite, saveMerged, type Board } from './formats'
  import { onSpaceChanged } from './ipc'
  import { loadSpace, space } from './space.svelte'
  import KCard from './board/KCard.svelte'
  import { History, addCard, columnOf, indexAt, locate, moveCard, moveColumn, removeCard, removeColumn, renameColumn, updateCard, view } from './board/model'
  import { previewBoard } from './board/preview'
  import { applyLoad, idle, mergeBoard, onExternal, same, settle } from './board/sync'
  import { openView } from './views'

  let { path }: { path: string } = $props()

  const SAVE_DELAY = 300
  const DRAG_START = 4

  let board = $state<Board | null>(null)
  let root = $state<HTMLDivElement>()
  let editing = $state<string | null>(null)
  let adding = $state<{ column: string; top: boolean } | null>(null)
  let addText = $state('')
  let renamingColumn = $state<string | null>(null)
  let columnText = $state('')
  let menu = $state<{ x: number; y: number; items: MenuItem[]; label: string } | null>(null)
  let drag = $state<{ kind: 'card' | 'col'; id: string; x: number; y: number; dx: number; dy: number; w: number; h: number; started: boolean; sx: number; sy: number; column: string; index: number } | null>(null)

  const history = new History()
  let timer: ReturnType<typeof setTimeout> | undefined
  let sync = idle()
  let lastWritten: Board | null = null
  let pending: Promise<void> = Promise.resolve()
  let warned = false
  let conflict = $state(false)
  let depart: (() => void) | null = null
  let alive = true

  const fail = (e: unknown) => toast(String(e))
  const chatOf = (id: string | null) => (id ? (chats.list.find((c) => c.id === id) ?? null) : null)

  function commit(next: Board, finishing = false) {
    if (!board || next === board || (access.readOnly && !finishing)) return
    if (access.readOnly) {
      board = next
      sync.dirty = true
      return
    }
    history.push($state.snapshot(board) as Board)
    board = next
    schedule()
  }

  function schedule() {
    if (access.readOnly) return
    sync.dirty = true
    if (conflict) return
    clearTimeout(timer)
    timer = setTimeout(flush, SAVE_DELAY)
  }

  function flush() {
    clearTimeout(timer)
    timer = undefined
    pending = pending.then(save)
    return pending
  }

  async function save() {
    if (!sync.dirty || !board || access.readOnly || conflict) return
    sync.dirty = false
    if (!inTauri) return settleNow()
    sync.inflight = true
    try {
      await write()
      warned = false
    } catch (e) {
      sync.dirty = true
      if (String(e) === GONE) toast(`${baseName(path).replace(/\.md$/i, '')} no longer exists. Your changes are kept, so use Save as… to save them`)
      else {
        if (!warned) toast(await writeFailure(e))
        warned = true
      }
    } finally {
      sync.inflight = false
      settleNow()
    }
  }

  async function write() {
    const stale = sync.stale || !lastWritten
    sync.stale = false
    const local = () => $state.snapshot(board) as Board
    const io = {
      local,
      read: () => boardRead(path),
      same,
      merge: mergeBoard,
      adopt: (merged: Board) => {
        board = merged
        history.clear()
      },
      write: (body: Board, base: Board) => boardWrite(path, body, base),
    }
    const r = await saveMerged(io, lastWritten ?? local(), stale)
    lastWritten = r.base
    if (same(local(), r.body)) board = structuredClone(r.base)
  }

  function settleNow() {
    const r = settle(sync)
    sync = r.state
    if (r.reload) void load()
  }

  async function load() {
    try {
      const next = inTauri ? await boardRead(path) : previewBoard()
      if (sync.dirty || sync.inflight) return void (sync.stale = true)
      const r = applyLoad(board && ($state.snapshot(board) as Board), next, lastWritten, history)
      lastWritten = r.lastWritten
      if (r.board) board = r.board
      if (alive && !depart) depart = arrive(path, { clean: () => !sync.dirty && !sync.inflight && !conflict, adopt: restore })
    } catch (e) {
      fail(e)
    }
  }

  const sameBoard = (a: string, b: string) => stable(JSON.parse(a)) === stable(JSON.parse(b))

  function restore(k: Kept) {
    const step = restoreStep(k, JSON.stringify(lastWritten ?? board), sameBoard)
    if (step === 'clean') return
    if (step === 'conflict') lastWritten = JSON.parse(k.base)
    board = JSON.parse(k.text)
    history.clear()
    conflict = step === 'conflict'
    sync.dirty = true
    schedule()
  }

  function reloadDisk() {
    conflict = false
    sync.dirty = false
    void load()
  }

  function keepMine() {
    conflict = false
    sync.stale = true
    schedule()
  }

  onMount(() => {
    void load()
    if (!space.info) void loadSpace().catch(fail)
    const off = onSpaceChanged((tool) => {
      if (tool !== 'kanban') return
      const r = onExternal(sync)
      sync = r.state
      if (r.reload) void load()
      else if (sync.dirty && !timer) schedule()
    })
    const close = openView(path, { kind: 'board', dirty: () => sync.dirty || sync.inflight, flush, text: () => (board ? JSON.stringify($state.snapshot(board)) : '') })
    return () => {
      alive = false
      close()
      depart?.()
      clearTimeout(timer)
      timer = undefined
      const text = board ? JSON.stringify($state.snapshot(board)) : ''
      void leave(path, 'board', { dirty: () => !!board && (sync.dirty || sync.inflight), text, base: JSON.stringify(lastWritten ?? board), attempt: flush })
      void off.then((f) => f())
    }
  })

  function undo(redo: boolean) {
    if (!board || access.readOnly) return
    const prev = redo ? history.redo($state.snapshot(board) as Board) : history.undo($state.snapshot(board) as Board)
    if (!prev) return
    board = prev
    schedule()
  }

  function onkeydown(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== 'z' || editing || adding || renamingColumn) return
    e.preventDefault()
    undo(e.shiftKey)
  }

  function allItems() {
    return [...space.items.vault, ...space.items.notes].filter((i) => !i.dir)
  }

  function resolve(target: string): string | null {
    const t = target.replace(/^\/+/, '').toLowerCase()
    const hit = allItems().find((i) => {
      const p = i.path.toLowerCase()
      return p === t || p === `${t}.md` || i.name.toLowerCase() === t || i.name.toLowerCase() === `${t}.md`
    })
    return hit ? `Workspace/${hit.path}` : null
  }

  function openLink(target: string) {
    const file = resolve(target)
    if (file) void openFile(file).catch(fail)
    else toast(`Note not found: ${target}`)
  }

  function toggle(id: string) {
    if (!board) return
    const at = locate(board, id)
    if (at) commit(updateCard(board, id, { done: !board.columns[at.col].cards[at.index].done }))
  }

  function commitEdit(id: string, text: string) {
    if (editing !== id || !board) return
    editing = null
    const at = locate(board, id)
    if (at && text !== board.columns[at.col].cards[at.index].text) commit(updateCard(board, id, { text }), true)
  }

  function commitAdd() {
    const target = adding
    const text = addText.trim()
    adding = null
    addText = ''
    if (target && text && board) commit(addCard(board, target.column, text, target.top).board, true)
  }

  function startAdd(column: string, top: boolean) {
    if (access.readOnly) return
    adding = { column, top }
    addText = ''
  }

  function focusOnMount(node: HTMLElement) {
    node.focus()
  }

  function field(node: HTMLInputElement | HTMLTextAreaElement) {
    node.focus()
    node.select()
  }

  function addKey(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      commitAdd()
    } else if (e.key === 'Escape') {
      adding = null
      addText = ''
    }
  }

  function columnKey(e: KeyboardEvent, id: string) {
    e.stopPropagation()
    if (e.key === 'Enter') {
      const title = columnText.trim()
      renamingColumn = null
      if (title && board) commit(renameColumn(board, id, title))
    } else if (e.key === 'Escape') renamingColumn = null
  }

  async function removeCol(id: string) {
    if (!board) return
    const col = columnOf(board, id)
    if (!col) return
    if (col.cards.length && !(await confirm({ title: 'Delete column', text: `Delete ${col.title} and its ${col.cards.length} cards?`, ok: 'Delete' }))) return
    commit(removeColumn(board!, id))
  }

  async function startChat(id: string) {
    if (!board) return
    const at = locate(board, id)
    if (!at) return
    const card = board.columns[at.col].cards[at.index]
    const file = view(card).links.map(resolve).find(Boolean) ?? undefined
    try {
      await newChat()
      const chat = chats.current
      await ask({ text: card.text, file })
      if (chat && board) commit(updateCard(board, id, { chat }))
    } catch (e) {
      fail(e)
    }
  }

  function cardMenu(e: MouseEvent, id: string) {
    e.preventDefault()
    if (!board) return
    const at = locate(board, id)
    if (!at) return
    const card = board.columns[at.col].cards[at.index]
    const v = view(card)
    const items: MenuItem[] = [
      { label: 'Edit', disabled: access.readOnly, run: () => (editing = id) },
      { label: card.done ? 'Mark not done' : 'Mark done', run: () => toggle(id) },
      { separator: true },
      { label: 'Open note', disabled: !v.links.some(resolve), run: () => openLink(v.links.find(resolve) ?? '') },
      { label: 'Start chat', run: () => void startChat(id) },
      { label: 'Copy link', run: () => void navigator.clipboard.writeText(`[[${baseName(path).replace(/\.md$/i, '')}#^${id}]]`).catch(fail) },
      { separator: true },
      { label: 'Delete', run: () => board && commit(removeCard(board, id)) },
    ]
    menu = { x: e.clientX, y: e.clientY, items, label: 'Card' }
  }

  function columnMenu(e: MouseEvent, id: string) {
    e.preventDefault()
    if (access.readOnly) return
    const col = board && columnOf(board, id)
    if (!col) return
    menu = {
      x: e.clientX,
      y: e.clientY,
      label: 'Column',
      items: [
        { label: 'Add card', run: () => startAdd(id, false) },
        { label: 'Rename', run: () => ((renamingColumn = id), (columnText = col.title)) },
        { separator: true },
        { label: 'Delete column', run: () => void removeCol(id) },
      ],
    }
  }

  function down(e: PointerEvent, kind: 'card' | 'col', id: string, column = '') {
    if (e.button !== 0 || editing || !board || access.readOnly) return
    const el = e.currentTarget as HTMLElement
    const r = el.getBoundingClientRect()
    drag = { kind, id, x: e.clientX, y: e.clientY, dx: e.clientX - r.left, dy: e.clientY - r.top, w: r.width, h: r.height, started: false, sx: e.clientX, sy: e.clientY, column, index: 0 }
    addEventListener('pointermove', move)
    addEventListener('pointerup', up)
    addEventListener('pointercancel', cancel)
  }

  function target(d: NonNullable<typeof drag>) {
    if (d.kind === 'col') {
      const cols = [...root!.querySelectorAll<HTMLElement>('[data-col]')].filter((c) => c.dataset.col !== d.id)
      d.index = indexAt(cols.map((c) => c.getBoundingClientRect().left + c.offsetWidth / 2), d.x)
      return
    }
    const hit = document.elementsFromPoint(d.x, d.y).find((n) => n instanceof HTMLElement && n.dataset.col && root!.contains(n)) as HTMLElement | undefined
    const col = hit ?? [...root!.querySelectorAll<HTMLElement>('[data-col]')].find((c) => {
      const r = c.getBoundingClientRect()
      return d.x >= r.left && d.x <= r.right
    })
    if (!col?.dataset.col) return
    d.column = col.dataset.col
    const cards = [...col.querySelectorAll<HTMLElement>('[data-card]')].filter((c) => c.dataset.card !== d.id)
    d.index = indexAt(cards.map((c) => c.getBoundingClientRect().top + c.offsetHeight / 2), d.y)
  }

  function move(e: PointerEvent) {
    if (!drag) return
    drag.x = e.clientX
    drag.y = e.clientY
    if (!drag.started && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < DRAG_START) return
    drag.started = true
    target(drag)
  }

  function end() {
    removeEventListener('pointermove', move)
    removeEventListener('pointerup', up)
    removeEventListener('pointercancel', cancel)
  }

  function up() {
    end()
    const d = drag
    drag = null
    if (!d?.started || !board) return
    commit(d.kind === 'card' ? moveCard(board, d.id, d.column, d.index) : moveColumn(board, d.id, d.index))
  }

  function cancel() {
    end()
    drag = null
  }

  $effect(() => {
    sync.busy = !!drag || !!editing || !!adding || !!renamingColumn
    if (!sync.busy) settleNow()
  })

  const shownColumns = $derived(board ? (drag?.started && drag.kind === 'col' ? board.columns.filter((c) => c.id !== drag!.id) : board.columns) : [])
  const dragCard = $derived.by(() => {
    if (!board || !drag || drag.kind !== 'card') return null
    const at = locate(board, drag.id)
    return at ? board.columns[at.col].cards[at.index] : null
  })
  const dragColumn = $derived(board && drag?.kind === 'col' ? columnOf(board, drag.id) : undefined)
</script>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="doc" bind:this={root} tabindex="0" role="application" aria-label="Kanban board" {onkeydown} onpointerdown={(e) => (e.target as HTMLElement).closest('input,textarea') || root?.focus()}>
  <div class="board" class:dragging={drag?.started}>
    {#each shownColumns as col, ci (col.id)}
      {#if drag?.started && drag.kind === 'col' && drag.index === ci}<div class="ghost-col"></div>{/if}
      {@render column(col)}
    {/each}
    {#if drag?.started && drag.kind === 'col' && drag.index >= shownColumns.length}<div class="ghost-col"></div>{/if}
  </div>

  {#if drag?.started}
    <div class="float" style:left="{drag.x - drag.dx}px" style:top="{drag.y - drag.dy}px" style:width="{drag.w}px">
      {#if dragCard}
        <KCard card={dragCard} chat={chatOf(dragCard.chat)} editing={false} {resolve} ontoggle={() => {}} onlink={() => {}} oncommit={() => {}} oncancel={() => {}} />
      {:else if dragColumn}
        <div class="col-head"><span class="ct">{dragColumn.title}</span><span class="n">{dragColumn.cards.length}</span></div>
      {/if}
    </div>
  {/if}
</div>
{#if conflict}<div class="disk"><DiskBar onreload={reloadDisk} onkeep={keepMine} /></div>{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => (menu = null)} />
{/if}

{#snippet column(col: Board['columns'][number])}
  <div class="col" data-col={col.id}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="col-head" onpointerdown={(e) => !(e.target as HTMLElement).closest('button,input') && down(e, 'col', col.id)} oncontextmenu={(e) => columnMenu(e, col.id)} ondblclick={() => !access.readOnly && ((renamingColumn = col.id), (columnText = col.title))}>
      {#if renamingColumn === col.id}
        <input class="rename" bind:value={columnText} use:field onkeydown={(e) => columnKey(e, col.id)} onblur={() => (renamingColumn = null)} aria-label="Column title" />
      {:else}
        <span class="ct">{col.title}</span>
      {/if}
      <span class="n">{col.cards.length}</span>
      {#if !access.readOnly}<button class="ib" aria-label="Add card to {col.title}" onclick={() => startAdd(col.id, true)}><Plus size={14} strokeWidth={1.5} /></button>{/if}
    </div>
    {#if adding?.column === col.id && adding.top}{@render adder()}{/if}
    {#each col.cards.filter((c) => !(drag?.started && drag.kind === 'card' && drag.id === c.id)) as card, i (card.id)}
      {#if drag?.started && drag.kind === 'card' && drag.column === col.id && drag.index === i}<div class="ghost" style:height="{drag.h}px"></div>{/if}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="slot" data-card={card.id} onpointerdown={(e) => down(e, 'card', card.id, col.id)} oncontextmenu={(e) => cardMenu(e, card.id)} ondblclick={() => !access.readOnly && (editing = card.id)}>
        <KCard {card} chat={chatOf(card.chat)} editing={editing === card.id} {resolve} ontoggle={() => toggle(card.id)} onlink={openLink} oncommit={(t) => commitEdit(card.id, t)} oncancel={() => (editing = null)} />
      </div>
    {/each}
    {#if drag?.started && drag.kind === 'card' && drag.column === col.id && drag.index >= col.cards.filter((c) => c.id !== drag!.id).length}<div class="ghost" style:height="{drag.h}px"></div>{/if}
    {#if adding?.column === col.id && !adding.top}{@render adder()}{/if}
    {#if !access.readOnly}<button class="add" onclick={() => startAdd(col.id, false)}><Plus size={14} strokeWidth={1.5} />Add card</button>{/if}
  </div>
{/snippet}

{#snippet adder()}
  <div class="adder"><textarea rows="2" bind:value={addText} use:focusOnMount onkeydown={addKey} onblur={commitAdd} placeholder="Card text" aria-label="New card text"></textarea></div>
{/snippet}

<style>
  .disk { position: absolute; top: 0; left: 0; right: 0; z-index: 3; display: grid; }
  .doc { position: absolute; inset: 0; background: var(--well); overflow-x: auto; overflow-y: hidden; outline: none; }
  .board { box-sizing: border-box; display: flex; gap: 12px; padding: 16px; height: 100%; width: max-content; align-items: flex-start; }
  .board.dragging { cursor: grabbing; }
  .col { width: 232px; flex: none; max-height: 100%; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .col-head { position: sticky; top: 0; z-index: 1; flex: none; background: var(--well); display: flex; align-items: center; gap: 8px; height: 24px; padding: 0 4px; font-size: 12px; color: var(--t2); cursor: default; user-select: none; }
  .ct { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .n { font-family: var(--font-code); color: var(--t3); font-variant-numeric: tabular-nums; }
  .ib { margin-left: auto; width: 24px; height: 24px; display: grid; place-items: center; border-radius: 6px; color: var(--t3); }
  .ib:hover { background: var(--fill); color: var(--t1); }
  .rename { flex: 1; min-width: 0; background: var(--raised); color: var(--t1); border: 0; border-radius: var(--r-key); font: inherit; height: 22px; padding: 0 6px; outline: 1.5px solid var(--acc); }
  .slot { flex: none; touch-action: none; }
  .ghost { border-radius: var(--r-ctl); box-shadow: inset 0 0 0 1.5px var(--acc); background: rgb(47 95 216 / .06); min-height: 40px; }
  .ghost-col { width: 232px; align-self: stretch; flex: none; border-radius: var(--r-ctl); box-shadow: inset 0 0 0 1.5px var(--acc); background: rgb(47 95 216 / .06); min-height: 64px; }
  .float { position: fixed; z-index: 40; pointer-events: none; transform: rotate(-1.5deg); border-radius: var(--r-ctl); box-shadow: 0 8px 24px rgb(0 0 0 / .35), 0 0 0 1px var(--acc); background: var(--raised); }
  .float .col-head { padding: 8px 12px; height: auto; }
  .add { height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 8px; border-radius: var(--r-ctl); color: var(--t3); font-size: 12px; }
  .add:hover { background: var(--fill); color: var(--t1); }
  .adder textarea { width: 100%; resize: none; background: var(--raised); color: var(--t1); font: inherit; border: 0; border-radius: var(--r-ctl); padding: 10px 12px; outline: 1.5px solid var(--acc); box-sizing: border-box; }
</style>

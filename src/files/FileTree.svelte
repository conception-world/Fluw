<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { FilePlus, FolderPlus } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { ask } from '../chat/state.svelte'
  import { confirm } from '../ui/confirm.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { project } from '../lib/ipc'
  import { absolutePath as absolute, fsReveal, onFsChanged } from './fs'
  import { hasDirtyUnder, openFile, removePath, renamePath } from '../editor/editors.svelte'
  import NameField from './NameField.svelte'
  import TreeRow from './TreeRow.svelte'
  import { commitCreate, commitRename, entryOf, hooks, move, nameOf, parentOf, reload, resetTree, rows, startCreate, startRename, toggle, trash, tree } from './tree.svelte'

  const fail = (e: unknown) => toast(String(e))
  const projectName = (project ?? '').split(/[\\/]/).filter(Boolean).pop() ?? ''
  const list = $derived(rows())
  const selectedAt = $derived(list.findIndex((r) => r.entry.path === tree.selected))
  const pending = $derived(tree.pending)

  let menu = $state<{ x: number; y: number; path: string } | null>(null)
  let box = $state<HTMLDivElement>()

  hooks.open = (path) => void openFile(path).catch(fail)
  hooks.moved = renamePath
  hooks.removed = removePath

  onMount(() => {
    void resetTree()
    const stop = onFsChanged((paths) => void reload(paths))
    return () => void stop.then((unlisten) => unlisten())
  })

  const copy = (text: string) => void navigator.clipboard.writeText(text).catch(fail)

  async function askTrash(path: string) {
    const ok = await confirm({ title: 'Move to trash', text: `Move ${nameOf(path)} to the trash?${hasDirtyUnder(path) ? ' Unsaved changes will be lost' : ''}`, ok: 'Move to trash' })
    if (ok) await trash(path)
  }

  function items(path: string): MenuItem[] {
    const file = !entryOf(path)?.dir
    return [
      ...(file ? [{ label: 'Open', run: () => hooks.open(path) }] : []),
      ...(file ? [{ label: 'Ask the AI', run: () => void ask({ file: path }).catch(fail) }] : []),
      { label: 'Rename', run: startRename },
      { separator: true },
      { label: 'Copy path', run: () => copy(absolute(path)) },
      { label: 'Copy relative path', run: () => copy(path) },
      { label: 'Reveal in File Explorer', run: () => void fsReveal(path).catch(fail) },
      { separator: true },
      { label: 'Move to trash', run: () => void askTrash(path) },
    ]
  }

  function menuAt(e: MouseEvent, path: string) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, path }
  }

  function closeMenu() {
    menu = null
    box?.focus()
  }

  async function select(path: string) {
    tree.selected = path
    await tick()
    box?.querySelector(`#row-${selectedAt}`)?.scrollIntoView({ block: 'nearest' })
  }

  async function onkeydown(e: KeyboardEvent) {
    if (tree.pending) return
    const current = list[selectedAt]?.entry
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const next = list[Math.min(list.length - 1, Math.max(0, selectedAt + (e.key === 'ArrowDown' ? 1 : -1)))]
      if (next) await select(next.entry.path)
    } else if (e.key === 'ArrowRight' && current?.dir) {
      if (!tree.open[current.path]) await toggle(current.path)
      else if (list[selectedAt + 1]?.depth > list[selectedAt].depth) await select(list[selectedAt + 1].entry.path)
    } else if (e.key === 'ArrowLeft' && current) {
      if (current.dir && tree.open[current.path]) await toggle(current.path)
      else if (parentOf(current.path)) await select(parentOf(current.path))
    } else if (e.key === 'Enter' && current) {
      if (current.dir) await toggle(current.path)
      else hooks.open(current.path)
    } else if ((e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) && current) {
      const r = box?.querySelector(`#row-${selectedAt}`)?.getBoundingClientRect()
      menu = { x: (r?.left ?? 0) + 24, y: r?.bottom ?? 0, path: current.path }
    } else return
    e.preventDefault()
  }

  function onDragOver(e: DragEvent) {
    if (!e.dataTransfer?.types.includes('text/x-fluw-path')) return
    e.preventDefault()
    tree.drop = ''
  }

  function onDrop(e: DragEvent) {
    e.preventDefault()
    tree.drop = null
    const from = e.dataTransfer?.getData('text/x-fluw-path')
    if (from) void move(from, '')
  }
</script>

<div class="head">
  <h2>{projectName}</h2>
  <div class="actions">
    <IconButton icon={FilePlus} label="New file" size={28} onclick={() => void startCreate('file')} />
    <IconButton icon={FolderPlus} label="New folder" size={28} onclick={() => void startCreate('dir')} />
  </div>
</div>
<div
  class="tree"
  class:drop={tree.drop === ''}
  role="tree"
  aria-label="Files"
  tabindex="0"
  aria-activedescendant={selectedAt >= 0 ? `row-${selectedAt}` : undefined}
  bind:this={box}
  {onkeydown}
  ondragover={onDragOver}
  ondragleave={() => (tree.drop = null)}
  ondrop={onDrop}
>
  {#if pending && pending.kind !== 'rename' && pending.parent === ''}
    <NameField depth={0} label={pending.kind === 'file' ? 'New file name' : 'New folder name'} onsubmit={(n) => void commitCreate(n)} oncancel={() => (tree.pending = null)} />
  {/if}
  {#each list as { entry, depth }, i (entry.path)}
    {#if pending?.kind === 'rename' && pending.path === entry.path}
      <NameField initial={entry.name} {depth} label="Name" onsubmit={(n) => void commitRename(entry.path, n)} oncancel={() => (tree.pending = null)} />
    {:else}
      <TreeRow {entry} {depth} id="row-{i}" onmenu={(e) => menuAt(e, entry.path)} />
    {/if}
    {#if pending && pending.kind !== 'rename' && pending.parent === entry.path}
      <NameField depth={depth + 1} label={pending.kind === 'file' ? 'New file name' : 'New folder name'} onsubmit={(n) => void commitCreate(n)} oncancel={() => (tree.pending = null)} />
    {/if}
  {/each}
</div>

{#if menu}
  <Menu items={items(menu.path)} x={menu.x} y={menu.y} label="File actions" onclose={closeMenu} />
{/if}

<style>
  .head { display: flex; align-items: center; justify-content: space-between; height: 32px; padding: 0 4px 0 8px; }
  h2 { margin: 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 500 13px/20px var(--font-ui); }
  .actions { display: flex; flex: none; }
  .tree { flex: 1; min-height: 0; overflow-y: auto; outline: none; border-radius: var(--r-ctl); }
  .tree.drop { background: var(--raised); }
</style>


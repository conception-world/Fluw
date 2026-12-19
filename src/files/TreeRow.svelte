<script lang="ts">
  import { Box, ChevronDown, ChevronRight, File, FileCode, FileImage, FileText, Folder, FolderOpen } from '@lucide/svelte'
  import type { Entry } from './fs'
  import { hooks, move, parentOf, startRename, toggle, tree } from './tree.svelte'

  let { entry, depth, id, onmenu }: { entry: Entry; depth: number; id: string; onmenu: (e: MouseEvent) => void } = $props()

  const CODE = ['luau', 'lua', 'ts', 'js', 'json', 'toml']
  const TEXT = ['md', 'txt']
  const IMAGE = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg']
  const MODEL = ['glb', 'fbx', 'obj']

  const open = $derived(!!tree.open[entry.path])
  const selected = $derived(tree.selected === entry.path)
  const dropDir = $derived(entry.dir ? entry.path : parentOf(entry.path))
  const Icon = $derived.by(() => {
    if (entry.dir) return open ? FolderOpen : Folder
    const ext = entry.name.slice(entry.name.lastIndexOf('.') + 1).toLowerCase()
    if (CODE.includes(ext)) return FileCode
    if (TEXT.includes(ext)) return FileText
    if (IMAGE.includes(ext)) return FileImage
    if (MODEL.includes(ext)) return Box
    return File
  })

  function activate() {
    tree.selected = entry.path
    if (entry.dir) void toggle(entry.path)
    else hooks.open(entry.path)
  }

  function onDragOver(e: DragEvent) {
    if (!e.dataTransfer?.types.includes('text/x-fluw-path')) return
    e.preventDefault()
    e.stopPropagation()
    tree.drop = dropDir
  }

  function onDrop(e: DragEvent) {
    e.preventDefault()
    e.stopPropagation()
    tree.drop = null
    const from = e.dataTransfer?.getData('text/x-fluw-path')
    if (from) void move(from, dropDir)
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="row"
  {id}
  class:selected
  class:drop={entry.dir && tree.drop === entry.path}
  role="treeitem"
  tabindex="-1"
  aria-selected={selected}
  aria-expanded={entry.dir ? open : undefined}
  data-pick={entry.dir ? undefined : ''}
  aria-level={depth + 1}
  style:padding-left="{8 + depth * 12}px"
  draggable="true"
  ondragstart={(e) => e.dataTransfer?.setData('text/x-fluw-path', entry.path)}
  ondragover={onDragOver}
  ondragleave={() => (tree.drop = null)}
  ondrop={onDrop}
  onclick={activate}
  ondblclick={() => {
    tree.selected = entry.path
    startRename()
  }}
  oncontextmenu={(e) => {
    tree.selected = entry.path
    onmenu(e)
  }}
>
  <span class="chev">
    {#if entry.dir}
      {#if open}<ChevronDown size={16} strokeWidth={1.5} />{:else}<ChevronRight size={16} strokeWidth={1.5} />{/if}
    {/if}
  </span>
  <span class="icon"><Icon size={16} strokeWidth={1.5} /></span>
  <span class="name" title={entry.name}>{entry.name}</span>
</div>

<style>
  .row { height: 28px; display: flex; align-items: center; gap: 6px; padding-right: 8px; border-radius: var(--r-ctl); color: var(--t2); font-size: 13px; cursor: default; white-space: nowrap; transition: background-color var(--fast) var(--ease); }
  .row:hover { background: var(--raised); }
  .row.selected { background: var(--fill); color: var(--t1); }
  .row.drop { background: var(--fill-hover); }
  .chev { width: 16px; flex: none; display: grid; place-items: center; color: var(--t3); }
  .icon { flex: none; display: grid; color: var(--t3); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
</style>


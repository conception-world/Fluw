<script lang="ts">
  import X from '@lucide/svelte/icons/x'
  import Lock from '@lucide/svelte/icons/lock'
  import { access } from '../lib/access.svelte'
  import ChevronDown from '@lucide/svelte/icons/chevron-down'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { ask } from '../chat/state.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { absolutePath, fsReveal } from '../files/fs'
  import { project } from '../lib/ipc'
  import { closeAllEditors, closeOthers, editors, isDirty, requestClose, saveAs, canSaveAs } from './editors.svelte'
  import { focus, moveTab, type Group } from './groups'
  import { baseName, projectPath, tabKind, tabLabel, tabSource } from './tabs'

  let { group }: { group: Group } = $props()

  let menu = $state<{ x: number; y: number; path: string } | null>(null)
  let dropAt = $state<number | null>(null)
  let strip: HTMLDivElement
  let stripWidth = $state(0)
  let overflowing = $state(false)
  let list = $state<{ x: number; y: number; anchor: number } | null>(null)

  $effect(() => {
    void group.active
    void group.tabs.join('\n')
    void stripWidth
    strip?.querySelector('.tab.on')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    overflowing = !!strip && strip.scrollWidth > strip.clientWidth + 1
  })

  function wheel(e: WheelEvent) {
    if (!e.deltaY || e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY) || strip.scrollWidth <= strip.clientWidth) return
    e.preventDefault()
    strip.scrollLeft += e.deltaY
  }

  function openList(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    list = { x: box.right, y: box.bottom + 4, anchor: box.height + 8 }
  }

  const openTabs = (): MenuItem[] => group.tabs.map((path) => ({ label: twin(path) ? `${name(path)}  ${folder(path)}` : name(path), checked: path === group.active, run: () => focus(editors, group.id, path) }))

  const name = (path: string) => tabLabel(path)
  const folder = (path: string) => projectPath(path, project ?? '').slice(0, Math.max(0, projectPath(path, project ?? '').lastIndexOf('/')))
  const twin = (path: string) => group.tabs.some((p) => p !== path && name(p) === name(path))
  const fail = (e: unknown) => toast(String(e))

  function items(path: string): MenuItem[] {
    const close: MenuItem[] = [
      { label: 'Close', keys: 'Mod+W', run: () => void requestClose(path, group.id) },
      { label: 'Close others', disabled: group.tabs.length < 2, run: () => void closeOthers(group.id, path) },
      { label: 'Close all', run: () => void closeAllEditors() },
    ]
    return [
      { label: 'Ask the AI', run: () => void ask({ file: tabSource(path) }).catch(fail) },
      ...(access.readOnly && canSaveAs(path) ? [{ label: 'Save as…', run: () => void saveAs(path).catch(fail) }] : []),
      { separator: true },
      ...close,
      { separator: true },
      { label: 'Copy path', run: () => void navigator.clipboard.writeText(absolutePath(tabSource(path))).catch(fail) },
      { label: 'Reveal in File Explorer', run: () => void fsReveal(tabSource(path)).catch(fail) },
    ]
  }

  function over(e: DragEvent, i: number) {
    if (!editors.drag) return
    e.preventDefault()
    e.stopPropagation()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    dropAt = e.clientX < box.left + box.width / 2 ? i : i + 1
  }

  function drop(e: DragEvent, at: number) {
    const drag = editors.drag
    dropAt = null
    if (!drag) return
    e.preventDefault()
    e.stopPropagation()
    moveTab(editors, drag.path, drag.from, group.id, at)
    editors.drag = null
  }
</script>

<div class="wrap">
<div
  class="tabs"
  bind:this={strip}
  onwheel={wheel}
  bind:clientWidth={stripWidth}
  role="tablist"
  tabindex="-1"
  ondragover={(e) => {
    if (!editors.drag) return
    e.preventDefault()
    dropAt = group.tabs.length
  }}
  ondragleave={(e) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && (dropAt = null)}
  ondrop={(e) => drop(e, group.tabs.length)}
>
  {#each group.tabs as path, i (path)}
    <div
      class="tab"
      class:on={path === group.active}
      class:before={dropAt === i}
      class:after={dropAt === group.tabs.length && i === group.tabs.length - 1}
      role="tab"
      tabindex="0"
      aria-selected={path === group.active}
      title={path}
      draggable="true"
      onclick={() => focus(editors, group.id, path)}
      onkeydown={(e) => e.key === 'Enter' && focus(editors, group.id, path)}
      onmousedown={(e) => e.button === 1 && e.preventDefault()}
      onauxclick={(e) => {
        if (e.button !== 1) return
        e.preventDefault()
        void requestClose(path, group.id)
      }}
      oncontextmenu={(e) => {
        e.preventDefault()
        focus(editors, group.id, path)
        menu = { x: e.clientX, y: e.clientY, path }
      }}
      ondragstart={(e) => {
        editors.drag = { path, from: group.id }
        e.dataTransfer?.setData('text/x-fluw-tab', path)
      }}
      ondragend={() => {
        editors.drag = null
        dropAt = null
      }}
      ondragover={(e) => over(e, i)}
      ondrop={(e) => drop(e, dropAt ?? i)}
    >
      <span class="name" class:gone={editors.docs[path]?.disk === 'deleted'}>{name(path)}</span>
      {#if twin(path)}<span class="dir">{folder(path)}</span>{/if}
      {#if editors.docs[path]?.disk === 'deleted'}<span class="dir">Deleted</span>{/if}
      <button class="x" class:dirty={access.readOnly || isDirty(path)} tabindex="-1" aria-label="Close {name(path)}" onclick={(e) => { e.stopPropagation(); void requestClose(path, group.id) }}>
        {#if access.readOnly}<span class="dot mark" aria-label="Read-only"><Lock size={12} strokeWidth={1.5} /></span>{/if}
        {#if isDirty(path)}<span class="dot" aria-label="Unsaved changes"></span>{/if}
        <span class="cross"><X size={14} strokeWidth={1.5} /></span>
      </button>
    </div>
  {/each}
</div>
{#if overflowing}
  <div class="more"><IconButton icon={ChevronDown} label="Open editors" size={28} onclick={openList} /></div>
{/if}
</div>
{#if list}
  <Menu items={openTabs()} x={list.x} y={list.y} anchor={list.anchor} label="Open editors" onclose={() => (list = null)} />
{/if}
{#if menu}
  <Menu items={items(menu.path)} x={menu.x} y={menu.y} label="Tab menu" onclose={() => (menu = null)} />
{/if}

<style>
  .wrap { flex: 1; min-width: 0; display: flex; align-items: center; }
  .more { flex: none; display: grid; place-items: center; padding: 0 4px; }
  .tabs { flex: 1; min-width: 0; display: flex; align-items: center; height: 36px; padding: 0 4px; gap: 2px; overflow-x: auto; overflow-y: hidden; }
  .tabs::-webkit-scrollbar { height: 4px; }
  .tabs::-webkit-scrollbar-thumb { border-radius: 2px; background: transparent; }
  .tabs:hover::-webkit-scrollbar-thumb { background: var(--hair); }
  .tab { position: relative; flex: none; max-width: 200px; min-width: 0; display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 6px 0 12px; border-radius: var(--r-ctl); color: var(--t2); font: 13px/20px var(--font-ui); cursor: default; white-space: nowrap; outline: none; transition: background-color var(--fast) var(--ease); }
  .tab:hover { background: var(--fill-hover); }
  .tab.on { background: var(--fill); color: var(--t1); }
  .tab:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .tab.before::before, .tab.after::after { content: ''; position: absolute; top: 4px; bottom: 4px; width: 2px; border-radius: 1px; background: var(--acc); }
  .tab.before::before { left: -2px; }
  .tab.after::after { right: -2px; }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .gone { text-decoration: line-through; }
  .dir { flex: none; max-width: 80px; overflow: hidden; text-overflow: ellipsis; color: var(--t3); font-size: 12px; }
  .x { flex: none; display: grid; place-items: center; width: 20px; height: 20px; border: 0; border-radius: var(--r-key); background: none; color: var(--t3); cursor: pointer; }
  .x:hover { background: var(--fill-hover); color: var(--t1); }
  .tab:hover .x:hover { background: var(--hair); }
  .x.dirty:not(:hover) .cross { display: none; }
  .x:not(.dirty) .dot, .x.dirty:hover .dot { display: none; }
  .x.dirty { grid-auto-flow: column; width: auto; min-width: 20px; gap: 4px; padding: 0 2px; }
  .dot.mark { width: auto; height: auto; background: none; display: grid; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--t2); }
</style>

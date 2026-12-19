<script lang="ts">
  import { ChevronDown, ChevronRight, Check, Minus, Plus, Undo2 } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { fsReveal } from '../files/fs'
  import { baseName } from '../editor/tabs'
  import { openDiff, openFile } from '../editor/editors.svelte'
  import { discard, git, resolve, stage, statusLetter, unstage, type Section } from './git.svelte'
  import type { GitFile } from './ipc'

  let { title, section, files }: { title: string; section: Section; files: GitFile[] } = $props()

  let open = $state(true)
  let menu = $state<{ x: number; y: number; file: GitFile } | null>(null)
  let headMenu = $state<{ x: number; y: number } | null>(null)

  const fail = (e: unknown) => toast(String(e))
  const dirOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))
  const paths = $derived(files.map((f) => f.path))
  const gone = (f: GitFile) => f.status === 'deleted'
  const primary = $derived(section === 'staged' ? { one: 'Unstage', all: 'Unstage all', icon: Minus } : section === 'conflicts' ? { one: 'Mark as resolved', all: 'Mark all as resolved', icon: Check } : { one: 'Stage', all: 'Stage all', icon: Plus })
  const apply = (list: string[]) => void (section === 'staged' ? unstage(list) : section === 'conflicts' ? resolve(list) : stage(list))
  const view = (f: GitFile) => (section === 'conflicts' ? void openFile(f.path).catch(fail) : openDiff(section === 'staged' ? 'staged' : 'working', f.path))
  const edit = (f: GitFile) => void openFile(f.path).catch(fail)

  function items(f: GitFile): MenuItem[] {
    return [
      { label: 'Open changes', disabled: section === 'conflicts', run: () => view(f) },
      { label: 'Open file', disabled: gone(f), run: () => edit(f) },
      { label: primary.one, run: () => apply([f.path]) },
      { label: 'Discard changes', disabled: section !== 'changes', run: () => void discard([f]) },
      { separator: true },
      { label: 'Copy path', run: () => void navigator.clipboard.writeText(f.path).catch(fail) },
      { label: 'Reveal in File Explorer', disabled: gone(f), run: () => void fsReveal(f.path).catch(fail) },
    ]
  }

  const headItems = (): MenuItem[] => [
    { label: primary.all, run: () => apply(paths) },
    ...(section === 'changes' ? [{ label: 'Discard all', run: () => void discard(files) }] : []),
  ]

  function headAt(e: MouseEvent | KeyboardEvent) {
    e.preventDefault()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const mouse = e instanceof MouseEvent && (e.clientX || e.clientY)
    headMenu = { x: mouse ? (e as MouseEvent).clientX : box.left + 16, y: mouse ? (e as MouseEvent).clientY : box.bottom }
  }

  function menuAt(e: MouseEvent | KeyboardEvent, f: GitFile) {
    e.preventDefault()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const mouse = e instanceof MouseEvent && (e.clientX || e.clientY)
    menu = { x: mouse ? (e as MouseEvent).clientX : box.left + 16, y: mouse ? (e as MouseEvent).clientY : box.bottom, file: f }
  }

  function keydown(e: KeyboardEvent, f: GitFile) {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) menuAt(e, f)
  }
</script>

<section aria-label={title}>
  <div class="head" role="presentation" oncontextmenu={headAt}>
    <button class="toggle" aria-expanded={open} onclick={() => (open = !open)} onkeydown={(e) => (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) && headAt(e)}>
      {#if open}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}
      <span class="title">{title}</span>
      <span class="count">{files.length}</span>
    </button>
    <span class="tools">
      {#if section === 'changes'}<IconButton icon={Undo2} label="Discard all" size={28} disabled={git.busy} onclick={() => void discard(files)} />{/if}
      <IconButton icon={primary.icon} label={primary.all} size={28} disabled={git.busy} onclick={() => apply(paths)} />
    </span>
  </div>
  {#if open}
    <ul>
      {#each files as f (f.path)}
        <li class="row">
          <button class="file" data-pick onclick={() => view(f)} ondblclick={() => !gone(f) && edit(f)} oncontextmenu={(e) => menuAt(e, f)} onkeydown={(e) => keydown(e, f)}>
            <span class="name" class:gone={gone(f)} title={baseName(f.path)}>{baseName(f.path)}</span>
            <span class="dir" title={f.path}>{dirOf(f.path)}</span>
            <span class="letter {f.status}">{statusLetter(f.status)}</span>
          </button>
          <span class="tools">
            {#if section === 'changes'}<IconButton icon={Undo2} label="Discard changes" size={28} disabled={git.busy} onclick={() => void discard([f])} />{/if}
            <IconButton icon={primary.icon} label={primary.one} size={28} disabled={git.busy} onclick={() => apply([f.path])} />
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if headMenu}
  <Menu items={headItems()} x={headMenu.x} y={headMenu.y} label="{title} actions" onclose={() => (headMenu = null)} />
{/if}

{#if menu}
  <Menu items={items(menu.file)} x={menu.x} y={menu.y} label="File actions" onclose={() => (menu = null)} />
{/if}

<style>
  .head { display: flex; align-items: center; height: 28px; }
  .toggle { flex: 1; min-width: 0; height: 28px; display: flex; align-items: center; gap: 4px; padding: 0 4px; border-radius: var(--r-ctl); color: var(--t2); font-size: 12px; text-align: left; }
  .toggle:hover { color: var(--t1); }
  .title { font-weight: 500; }
  .count { font: 11px var(--font-code); color: var(--t3); }
  .tools { flex: none; display: flex; opacity: 0; transition: opacity var(--fast) var(--ease); }
  .head:hover .tools, .head:focus-within .tools, .row:hover .tools, .row:focus-within .tools { opacity: 1; }
  ul { list-style: none; margin: 0; padding: 0; }
  .row { height: 28px; display: flex; align-items: center; border-radius: var(--r-ctl); transition: background-color var(--fast) var(--ease); }
  .row:hover { background: var(--raised); }
  .file { flex: 1; min-width: 0; height: 28px; display: flex; align-items: center; gap: 6px; padding: 0 8px 0 22px; color: var(--t1); font-size: 13px; text-align: left; }
  .name { flex: none; max-width: 70%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name.gone { text-decoration: line-through; color: var(--t3); }
  .dir { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t3); font-size: 12px; }
  .letter { flex: none; width: 12px; text-align: center; font: 500 11px var(--font-code); color: var(--t2); }
  .letter.modified, .letter.renamed { color: var(--warn); }
  .letter.added, .letter.untracked { color: var(--good); }
  .letter.deleted, .letter.conflicted { color: var(--bad); }
</style>

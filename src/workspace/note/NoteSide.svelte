<script module lang="ts">
  const KEY = 'fluw.noteSide'
  const MIN = 200
  const MAX = 480
  const WIDTH = 240

  function stored(): { open?: boolean; width?: number; shut?: string[] } {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? '{}') ?? {}
    } catch {
      return {}
    }
  }

  const clamp = (w: number) => Math.round(Math.min(MAX, Math.max(MIN, w)))
  const was = stored()

  export const noteSide = $state({
    open: was.open ?? true,
    width: clamp(Number(was.width) || WIDTH),
    shut: Array.isArray(was.shut) ? was.shut : ([] as string[]),
  })

  export function saveNoteSide() {
    try {
      localStorage.setItem(KEY, JSON.stringify(noteSide))
    } catch {}
  }

  export function toggleNoteSide() {
    noteSide.open = !noteSide.open
    saveNoteSide()
  }
</script>

<script lang="ts">
  import { ChevronDown, ChevronRight } from '@lucide/svelte'
  import Menu from '../../ui/Menu.svelte'
  import type { MenuItem } from '../../lib/menu'
  import { toast } from '../../ui/toast.svelte'
  import { fsReadText } from '../../files/fs'
  import { openFile } from '../../editor/editors.svelte'
  import { openNoteAt } from './reveal.svelte'
  import { onSpaceChanged, spaceIndex, spaceList } from '../ipc'
  import type { IndexNote, Tool } from '../types'
  import { backlinks, outgoing, resolveLink, snippet } from './links'
  import { vaultIndex } from './index.svelte'
  import type { Heading } from './markdown'

  let {
    path,
    tool,
    heads,
    active,
    onjump,
    onlink,
  }: { path: string; tool: Tool; heads: Heading[]; active: number; onjump: (i: number) => void; onlink: (target: string) => void } = $props()

  let local = $state<{ notes: IndexNote[]; files: string[] }>({ notes: [], files: [] })
  let lines = $state<Record<string, string[]>>({})
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const fail = (e: unknown) => toast(String(e))
  const nameOf = (p: string) => p.slice(p.lastIndexOf('/') + 1).replace(/\.md$/i, '')

  $effect(() => {
    if (tool === 'vault') return
    const t = tool
    let live = true
    const load = () =>
      Promise.all([spaceIndex(t), spaceList(t)]).then(([notes, items]) => {
        if (live) local = { notes, files: items.filter((i) => !i.dir).map((i) => i.path) }
      }, fail)
    void load()
    const off = onSpaceChanged((changed) => changed === t && void load())
    return () => {
      live = false
      void off.then((f) => f())
    }
  })

  const index = $derived(tool === 'vault' ? vaultIndex : local)
  const back = $derived(
    backlinks(index.notes, path, index.files).filter((b, i, all) => b.from !== path && all.findIndex((o) => o.from === b.from && o.line === b.line) === i),
  )
  const outs = $derived(outgoing(index.notes, path, index.files).filter((l, i, all) => all.findIndex((o) => o.target.toLowerCase() === l.target.toLowerCase()) === i))
  const top = $derived(Math.min(...heads.map((h) => h.level)))

  const sources = $derived([...new Set(back.map((b) => b.from))].join('\n'))

  $effect(() => {
    void index.notes
    const froms = sources ? sources.split('\n') : []
    let live = true
    void Promise.all(froms.map((f) => fsReadText(`Workspace/${f}`).then((t) => [f, t.split(/\r?\n/)] as const, () => [f, [] as string[]] as const))).then((all) => {
      if (live) lines = Object.fromEntries(all)
    })
    return () => (live = false)
  })

  const openBack = (from: string, line: number) => void openNoteAt(`Workspace/${from}`, line).catch(fail)
  const openLink = (l: { target: string; resolved: string | null }) => (l.resolved ? void openFile(`Workspace/${l.resolved}`).catch(fail) : onlink(l.target))

  function fold(name: string) {
    noteSide.shut = noteSide.shut.includes(name) ? noteSide.shut.filter((s) => s !== name) : [...noteSide.shut, name]
    saveNoteSide()
  }

  function context(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, items }
  }

  function drag(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const x0 = e.clientX
    const w0 = noteSide.width
    const move = (m: PointerEvent) => (noteSide.width = clamp(w0 - (m.clientX - x0)))
    const up = () => {
      el.removeEventListener('pointermove', move)
      el.removeEventListener('pointerup', up)
      saveNoteSide()
    }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', up)
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') noteSide.width = clamp(noteSide.width + 16)
    else if (e.key === 'ArrowRight') noteSide.width = clamp(noteSide.width - 16)
    else return
    e.preventDefault()
    saveNoteSide()
  }

  function reset() {
    noteSide.width = WIDTH
    saveNoteSide()
  }
</script>

{#snippet title(name: string, count?: number)}
  {@const Chevron = noteSide.shut.includes(name) ? ChevronRight : ChevronDown}
  <button class="h" aria-expanded={!noteSide.shut.includes(name)} onclick={() => fold(name)}>
    <Chevron size={14} strokeWidth={1.5} />{name}{#if count !== undefined}<span class="n">{count}</span>{/if}
  </button>
{/snippet}

<aside class="side" style:width="{noteSide.width}px" aria-label="Note panel">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div
    class="grip"
    role="separator"
    tabindex="0"
    aria-label="Resize note panel"
    aria-orientation="vertical"
    aria-valuenow={noteSide.width}
    aria-valuemin={MIN}
    aria-valuemax={MAX}
    onpointerdown={drag}
    ondblclick={reset}
    onkeydown={key}
  ></div>

  {@render title('Outline')}
  {#if !noteSide.shut.includes('Outline')}
    {#each heads as h, i (h.pos)}
      <button
        class="o"
        class:on={i === active}
        style:padding-left="{8 + (h.level - top) * 12}px"
        onclick={() => onjump(i)}
        oncontextmenu={(e) => context(e, [{ label: 'Go to heading', run: () => onjump(i) }])}>{h.text || 'Untitled heading'}</button
      >
    {:else}
      <p class="none">No headings</p>
    {/each}
  {/if}

  {@render title('Backlinks', back.length)}
  {#if !noteSide.shut.includes('Backlinks')}
    {#each back as b (`${b.from}:${b.line}`)}
      <button class="bl" onclick={() => openBack(b.from, b.line)} oncontextmenu={(e) => context(e, [{ label: 'Open', run: () => openBack(b.from, b.line) }])}>
        <b>{nameOf(b.from)}</b>
        <span>{#each snippet(lines[b.from]?.[b.line - 1] ?? '', (t) => resolveLink(t, b.from, index.files) === path) as p}{#if p.on}<em>{p.text}</em>{:else}{p.text}{/if}{/each}</span>
      </button>
    {:else}
      <p class="none">No backlinks</p>
    {/each}
  {/if}

  {@render title('Links', outs.length)}
  {#if !noteSide.shut.includes('Links')}
    {#each outs as l (l.target)}
      <button class="o" class:miss={!l.resolved} onclick={() => openLink(l)} oncontextmenu={(e) => context(e, [{ label: l.resolved ? 'Open' : 'Create note', run: () => openLink(l) }])}>
        <span class="cut">{l.resolved ? nameOf(l.resolved) : l.target}</span>{#if !l.resolved}<small>Not created</small>{/if}
      </button>
    {:else}
      <p class="none">No links</p>
    {/each}
  {/if}
</aside>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Note panel" onclose={() => (menu = null)} />
{/if}

<style>
  .side { position: relative; flex: none; max-width: 100%; display: flex; flex-direction: column; gap: 2px; min-height: 0; margin: 6px 6px 6px 0; padding: 0 8px 8px; border-radius: var(--r-ctl); background: var(--surface); font: 12px/16px var(--font-ui); overflow-y: auto; }
  .grip { position: absolute; top: 0; bottom: 0; left: 0; width: 6px; cursor: col-resize; outline: none; }
  .grip:hover, .grip:focus-visible { background: color-mix(in srgb, var(--acc-t) 25%, transparent); }
  .h { flex: none; display: flex; align-items: center; gap: 6px; height: 24px; margin: 8px 0 2px; padding: 0 4px; border-radius: 6px; color: var(--t2); font: 500 12px var(--font-ui); text-align: left; }
  .h:hover { color: var(--t1); }
  .h > :global(svg) { flex: none; color: var(--t3); }
  .n { margin-left: auto; font: 11px var(--font-code); font-variant-numeric: tabular-nums; color: var(--t3); }
  .o { flex: none; display: flex; align-items: center; gap: 8px; height: 24px; padding: 0 8px; border-radius: 6px; color: var(--t3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-align: left; font: inherit; transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .o:hover { background: var(--raised); color: var(--t2); }
  .o.on { background: var(--raised); color: var(--t1); }
  .o.miss small { margin-left: auto; flex: none; font-size: 11px; }
  .cut { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .bl { flex: none; display: flex; flex-direction: column; gap: 2px; padding: 6px 8px; border-radius: 6px; text-align: left; font: inherit; transition: background-color var(--fast) var(--ease); }
  .bl:hover { background: var(--raised); }
  .bl b { font-weight: 500; color: var(--t1); }
  .bl span { color: var(--t3); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .bl em { font-style: normal; color: var(--acc-t); }
  .none { margin: 0; padding: 0 8px; height: 24px; display: flex; align-items: center; color: var(--t3); }
</style>

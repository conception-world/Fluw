<script lang="ts">
  import { Undo2 } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import Tally from '../chat/Tally.svelte'
  import { tip } from '../ui/tip'
  import type { FileChange } from '../chat/types'
  import { chipText, splitPath, statusLetter } from './review'

  let {
    files,
    selected,
    onselect,
    busy,
    ondiscard,
    others = {},
  }: { files: FileChange[]; selected: string | null; busy: boolean; onselect: (path: string) => void; ondiscard: (path: string) => void; others?: Record<string, string[]> } = $props()

  let menu = $state<{ x: number; y: number; path: string } | null>(null)

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    const i = files.findIndex((f) => f.path === selected)
    const next = files[Math.max(0, Math.min(files.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]
    if (!next) return
    e.preventDefault()
    onselect(next.path)
    document.getElementById(`rf-${next.path}`)?.focus()
  }
</script>

<div class="list" role="group" aria-label="Changed files">
  {#each files as f (f.path)}
    {@const p = splitPath(f.path)}
    <div class="row" class:on={f.path === selected}>
      <button
        id="rf-{f.path}"
        class="pick"
        aria-current={f.path === selected}
        {onkeydown}
        oncontextmenu={(e) => {
          e.preventDefault()
          menu = { x: e.clientX, y: e.clientY, path: f.path }
        }}
        onclick={() => onselect(f.path)}>
        <span class="st">{statusLetter(f.status)}</span>
        <span class="name">{p.name}</span>
        {#if p.dir}<span class="dir"><bdi>{p.dir}</bdi></span>{/if}
        {#if others[f.path]}<span class="also" use:tip={`Also changed by: ${others[f.path].join(', ')}`}>{chipText(others[f.path])}</span>{/if}
      </button>
      <span class="num"><Tally added={f.added} removed={f.removed} /></span>
      <button class="undo" aria-label="Discard file" disabled={busy} use:tip={'Discard file'} onclick={() => ondiscard(f.path)}>
        <Undo2 size={16} strokeWidth={1.5} />
      </button>
    </div>
  {/each}
</div>

{#if menu}
  {@const path = menu.path}
  <Menu items={[{ label: 'Discard file', run: () => ondiscard(path) }]} x={menu.x} y={menu.y} label="File actions" onclose={() => (menu = null)} />
{/if}

<style>
  .list { width: 240px; max-width: 100%; flex: none; min-height: 0; overflow: auto; padding: 0 8px 8px; }
  .row { position: relative; display: flex; align-items: center; height: 32px; border-radius: var(--r-ctl); }
  .row:hover { background: var(--raised); }
  .row.on { background: var(--fill); }
  .pick { flex: 1; min-width: 0; height: 32px; display: flex; align-items: baseline; gap: 8px; padding: 0 8px; border-radius: var(--r-ctl); text-align: left; font-size: 13px; line-height: 32px; }
  .st { width: 10px; flex: none; font: 12px/32px var(--font-code); color: var(--t3); }
  .name { flex: none; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t1); }
  .dir { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; font-size: 12px; color: var(--t3); }
  .also { flex: none; max-width: 96px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 0 6px; border-radius: var(--r-key); background: var(--fill); font-size: 11px; line-height: 18px; color: var(--t3); }
  .num { flex: none; padding-right: 8px; }
  .undo:disabled { opacity: .5; }
  .undo { position: absolute; right: 4px; width: 24px; height: 24px; display: none; place-items: center; border-radius: var(--r-key); background: var(--fill); color: var(--t2); }
  .undo:hover { color: var(--t1); }
  .row:hover .undo, .row:focus-within .undo { display: grid; }
  .row:hover .num, .row:focus-within .num { visibility: hidden; }
</style>

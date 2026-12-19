<script lang="ts">
  import { ChevronDown } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import Lock from '@lucide/svelte/icons/lock'
  import { access } from '../lib/access.svelte'
  import StudioChip from './StudioChip.svelte'
  import UsageChip from './UsageChip.svelte'
  import WindowControls from '../ui/WindowControls.svelte'
  import { toast } from '../ui/toast.svelte'
  import { project, projectOpen, recentList, type Recent } from '../lib/ipc'
  import type { MenuItem } from '../lib/menu'

  let { onopen }: { onopen: () => void } = $props()

  const name = project ? (project.split(/[\\/]/).filter(Boolean).at(-1) ?? project) : 'Fluw'
  let menu = $state<{ x: number; y: number; anchor: number; items: MenuItem[] } | null>(null)

  let closedAt = 0
  let swallow = false

  function closeMenu() {
    closedAt = performance.now()
    menu = null
  }

  async function showMenu(e: MouseEvent) {
    if (swallow) {
      swallow = false
      return
    }
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const others = (await recentList().catch(() => [] as Recent[])).filter((p) => p.path !== project).slice(0, 9)
    const items: MenuItem[] = others.map((p) => ({
      label: p.name,
      run: () => void projectOpen(p.path).catch((err) => toast(String(err))),
    }))
    if (items.length) items.push({ separator: true })
    items.push({ label: 'Open folder…', keys: 'Mod+O', run: onopen })
    menu = { x: r.left, y: r.bottom + 4, anchor: r.height + 8, items }
  }
</script>

<header class="bar" data-tauri-drag-region>
  <button class="project" aria-haspopup="menu" title={project ?? name} onpointerdown={() => (swallow = performance.now() - closedAt < 50)} onclick={showMenu}>
    <span class="name">{name}</span>
    <ChevronDown size={14} strokeWidth={1.5} />
  </button>
  {#if access.readOnly}<span class="ro"><Lock size={14} strokeWidth={1.5} />Read-only</span>{/if}
  <UsageChip />
  <StudioChip />
  <WindowControls />
</header>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} anchor={menu.anchor} label="Projects" onclose={closeMenu} />
{/if}

<style>
  .bar { container-type: inline-size; min-width: 0; height: 40px; display: flex; align-items: center; gap: 12px; padding-left: 6px; }
  .bar > :global(*) { flex: none; }
  .project {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 40%;
    height: 28px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    font-weight: 500;
    color: var(--t1);
    transition: background-color var(--fast) var(--ease);
  }
  .project:hover { background: var(--surface); }
  .project :global(svg) { flex: none; color: var(--t3); }
  .ro { display: inline-flex; align-items: center; gap: 6px; height: 22px; padding: 0 8px; margin-left: -6px; border-radius: var(--r-ctl); background: var(--surface); color: var(--t2); font-size: 12px; white-space: nowrap; }
  .ro :global(svg) { color: var(--t3); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>

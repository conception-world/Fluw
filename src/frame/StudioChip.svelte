<script lang="ts">
  import Menu from '../ui/Menu.svelte'
  import { tip } from '../ui/tip'
  import type { MenuItem } from '../lib/menu'
  import { placeItems, studio } from '../studio/studio.svelte'
  import { toast } from '../ui/toast.svelte'
  import CreateDialog from '../yeet/CreateDialog.svelte'
  import YeetGuide from '../yeet/YeetGuide.svelte'
  import { usesYeet } from '../yeet/ipc'
  import { chipView, menuActions, yeet, yeetMenu } from '../yeet/yeet.svelte'

  let menu = $state<{ x: number; y: number; anchor: number; items: MenuItem[] } | null>(null)
  let closedAt = 0
  let swallow = false

  const view = $derived(chipView(studio, yeet.status.phase, yeet.status.connected, yeet.syncing, usesYeet(yeet.status)))

  function closeMenu() {
    closedAt = performance.now()
    menu = null
  }

  function show(e: MouseEvent) {
    e.preventDefault()
    if (swallow) {
      swallow = false
      return
    }
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = { x: r.left, y: r.bottom + 4, anchor: r.height + 8 }
    const link = () =>
      void placeItems().then(
        (items) => (menu = { ...at, items }),
        (e) => toast(String(e)),
      )
    menu = { ...at, items: [{ label: 'Link a place…', run: link }, { separator: true }, ...yeetMenu(yeet.status, menuActions)] }
  }
</script>

<button class="chip" aria-haspopup="menu" aria-label={view.label} use:tip={view.tip} onpointerdown={() => (swallow = performance.now() - closedAt < 50)} onclick={show} oncontextmenu={show}>
  <span class="dot {view.tone}"></span>
  <span class="label">{view.label}</span>
</button>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} anchor={menu.anchor} label="Studio" onclose={closeMenu} />
{/if}

{#if yeet.ui === 'create'}
  <CreateDialog onclose={() => (yeet.ui = null)} />
{:else if yeet.ui === 'guide'}
  <YeetGuide onclose={() => (yeet.ui = null)} />
{/if}

<style>
  .chip {
    height: 28px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    font-size: 12px;
    color: var(--t2);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .chip:hover { background: var(--surface); color: var(--t1); }
  .dot { flex: none; width: 8px; height: 8px; border-radius: 50%; transition: background-color var(--fast) var(--ease); }
  .dot.good { background: var(--good); }
  .dot.busy { background: var(--warn); }
  .dot.away { background: var(--acc); }
  .dot.bad { background: var(--bad); }
  @container (max-width: 820px) {
    .chip { gap: 0; }
    .label { display: none; }
  }
</style>

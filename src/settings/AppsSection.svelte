<script lang="ts">
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { menuActions, openGuide, ownedElsewhere, phaseLine, takeOver, toggleYeet, yeet, yeetMenu } from '../yeet/yeet.svelte'
  import { usesYeet } from '../yeet/ipc'
  import { CLI_NAMES } from './mcp'
  import { robloxMcpStatus, STUDIO_MCP_OFF, type Cli, type RobloxMcp } from './ipc'
  import { openSettings } from './store.svelte'

  let roblox = $state<RobloxMcp | null>(null)
  let menu = $state<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null)

  const phase = $derived(yeet.status.phase)
  const running = $derived(phase.kind === 'running' || phase.kind === 'starting')
  const yeetText = $derived(usesYeet(yeet.status) ? phaseLine(phase, yeet.status.connected) : 'Optional. Syncs the project files with Studio through the Yeet plugin')

  const mcpText = $derived.by(() => {
    if (!roblox) return 'Checking…'
    if (!roblox.launcher) return STUDIO_MCP_OFF
    const clis = (['claude', 'codex'] as Cli[]).filter((c) => roblox?.[c] !== 'noCli')
    const missing = clis.filter((c) => roblox?.[c] === 'missing')
    if (!clis.length) return 'Install Claude Code or Codex first'
    if (missing.length) return `Not installed in ${missing.map((c) => CLI_NAMES[c]).join(' and ')}`
    return `Installed in ${clis.map((c) => CLI_NAMES[c]).join(' and ')}`
  })

  onMount(() => {
    void robloxMcpStatus().then((s) => (roblox = s)).catch((e) => toast(String(e)))
  })

  const integrations = () => openSettings('integrations')

  function context(e: MouseEvent, label: string, items: MenuItem[]) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, label, items }
  }
</script>

<section>
  <h2>Apps</h2>
  <p class="lead">What Fluw talks to outside the editor. Each one is set up where it lives; these rows take you there</p>
  <div class="rows">
    <div class="row" role="group" aria-label="Studio MCP" oncontextmenu={(e) => context(e, 'Studio MCP', [{ label: 'Show in Integrations', run: integrations }])}>
      <div class="txt"><b>Studio MCP</b><span title={mcpText}>{mcpText}</span></div>
      <Button variant="ghost" onclick={integrations}>Show in Integrations</Button>
    </div>
    <div class="row" role="group" aria-label="Yeet" oncontextmenu={(e) => context(e, 'Yeet', yeetMenu(yeet.status, menuActions))}>
      <div class="txt"><b>Yeet</b><span title={yeetText}>{yeetText}</span></div>
      {#if !(running && yeet.status.connected)}
        <Button variant="ghost" onclick={openGuide}>Set up</Button>
      {/if}
      {#if ownedElsewhere(phase)}
        <Button onclick={() => void takeOver()}>Take over Yeet</Button>
      {:else if running}
        <Button onclick={() => void toggleYeet()}>Stop Yeet</Button>
      {:else}
        <Button onclick={() => void toggleYeet()}>Start Yeet</Button>
      {/if}
    </div>
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { display: block; color: var(--t3); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>

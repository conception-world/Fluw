<script lang="ts">
  import { ExternalLink } from '@lucide/svelte'
  import { onMount } from 'svelte'
  import { openFile } from '../editor/editors.svelte'
  import { fsCreateFile } from '../files/fs'
  import { project } from '../lib/ipc'
  import type { MenuItem } from '../lib/menu'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { rulesList, rulesSync, type RuleFile } from './ipc'
  import { formatBytes, support } from './rules'
  import { closeSettings, saveSettings, settings } from './store.svelte'

  let files = $state<RuleFile[]>([])
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const fail = (e: unknown) => toast(String(e))
  const load = () => void rulesList().then((list) => (files = list)).catch(fail)

  onMount(load)
  $effect(() => {
    void settings.value.mirrorAgents
    load()
  })

  const absolute = (f: RuleFile) => (f.scope === 'global' || !project ? f.path : `${project.replace(/[\\/]$/, '')}/${f.path}`)

  async function open(f: RuleFile) {
    try {
      if (f.bytes === null) {
        await fsCreateFile(f.path)
        load()
      }
      await openFile(f.path)
      closeSettings()
    } catch (e) {
      fail(e)
    }
  }

  function context(e: MouseEvent, f: RuleFile) {
    e.preventDefault()
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: f.bytes === null ? 'Create' : 'Open', run: () => void open(f) },
        { label: 'Copy path', run: () => void navigator.clipboard.writeText(absolute(f)).then(() => toast('Copied'), fail) },
      ],
    }
  }

  async function toggle() {
    await saveSettings((s) => ({ ...s, mirrorAgents: !s.mirrorAgents }))
    if (settings.value.mirrorAgents) await rulesSync().catch(fail)
    load()
  }
</script>

<section>
  <h2>Rules</h2>
  <p class="lead">What each AI reads before it starts. Click a file to open it</p>
  <div class="rows">
    {#each files as f (f.path)}
      <div class="row" role="presentation" oncontextmenu={(e) => context(e, f)}>
        <div class="txt"><b>{f.label}</b><span class="mono">{support(f)}</span></div>
        {#if f.bytes !== null}<span class="size mono">{formatBytes(f.bytes)}</span>{/if}
        <Button variant="secondary" icon={f.bytes === null ? undefined : ExternalLink} onclick={() => void open(f)}>{f.bytes === null ? 'Create' : 'Open'}</Button>
      </div>
    {/each}
    <div class="row">
      <div class="txt"><b>Keep AGENTS.md in step with CLAUDE.md</b><span>Every time CLAUDE.md is saved, Codex gets the same rules</span></div>
      <Toggle label="Keep AGENTS.md in step with CLAUDE.md" pressed={settings.value.mirrorAgents} onclick={() => void toggle()}>{settings.value.mirrorAgents ? 'On' : 'Off'}</Toggle>
    </div>
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Rule file" onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .mono { font-family: var(--font-code); font-variant-numeric: tabular-nums; }
  .size { color: var(--t3); font-size: 12px; }
</style>

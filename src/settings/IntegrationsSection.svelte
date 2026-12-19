<script lang="ts">
  import { Lock, Plus } from '@lucide/svelte'
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { confirm } from '../ui/confirm.svelte'
  import { tip } from '../ui/tip'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { project } from '../lib/ipc'
  import AddConnection from './AddConnection.svelte'
  import { CLI_NAMES, SHORT_CLI, middle } from './mcp'
  import { mcpCopy, mcpList, mcpRemove, mcpSetOn, robloxMcpInstall, robloxMcpStatus, STUDIO_MCP_OFF, type Cli, type McpServer, type RobloxMcp } from './ipc'
  import { mcpTests as tests, offerSignIn, signInItems, testMcp } from './mcpSignIn.svelte'

  const LOCKED = 'Edit .mcp.json in the project'

  let servers = $state<McpServer[]>([])
  let roblox = $state<RobloxMcp | null>(null)
  let menu = $state<{ x: number; y: number; anchor?: number; items: MenuItem[] } | null>(null)
  let adding = $state<{ name?: string; command?: string } | null>(null)
  let installing = $state(false)

  const installed = $derived<Cli[]>((['claude', 'codex'] as const).filter((c) => roblox?.[c] !== 'noCli'))
  const robloxMissing = $derived(!!roblox && (roblox.claude === 'missing' || roblox.codex === 'missing'))
  const hasRoblox = $derived(servers.some((s) => s.roblox))
  const hasBlender = $derived(servers.some((s) => s.name.toLowerCase().includes('blender')))

  onMount(() => {
    void robloxMcpStatus().then((s) => (roblox = s)).catch((e) => toast(String(e)))
    void refresh()
  })

  async function act(work: () => Promise<McpServer[]>) {
    try {
      servers = await work()
      offerSignIn(servers)
    } catch (e) {
      toast(String(e))
    }
  }

  const refresh = () => project && act(() => mcpList(project!))

  const setOn = (s: McpServer, on: boolean) => project && act(() => mcpSetOn(project!, s.name, on))

  async function remove(s: McpServer, cli: Cli) {
    const where = s.scope === 'project' ? 'this project' : 'every project'
    if (!project || !(await confirm({ title: `Remove ${label(s)} from ${CLI_NAMES[cli]}?`, text: `Agents in ${CLI_NAMES[cli]} stop seeing it in ${where}`, ok: 'Remove' }))) return
    await act(() => mcpRemove(project!, s.name, cli))
  }

  async function install() {
    installing = true
    try {
      roblox = await robloxMcpInstall()
      await refresh()
    } catch (e) {
      toast(String(e))
    }
    installing = false
  }

  const label = (s: McpServer) => (s.roblox ? 'Roblox Studio' : s.title)
  const managed = (s: McpServer) => (s.plugin ? `Managed by the ${s.plugin} plugin in Claude Code` : undefined)

  function openMenu(e: MouseEvent, s: McpServer) {
    e.preventDefault()
    if (s.scope === 'builtin') return
    const missing = installed.filter((c) => !s.clis.includes(c))
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'Test', run: () => void testMcp(s) },
        ...signInItems(s),
        { label: s.on ? 'Turn off in this project' : 'Turn on in this project', run: () => void setOn(s, !s.on) },
        { separator: true },
        ...missing.map((c) => ({ label: `Copy to ${CLI_NAMES[c]}`, disabled: !!s.plugin, hint: managed(s), run: () => project && void act(() => mcpCopy(project!, s.name, c)) })),
        ...s.clis.map((c) => {
          const locked = c === 'claude' && s.locked
          return { label: `Remove from ${CLI_NAMES[c]}`, disabled: locked, hint: locked ? (managed(s) ?? LOCKED) : undefined, run: () => void remove(s, c) }
        }),
      ],
    }
  }

  function signIn(e: MouseEvent, items: MenuItem[]) {
    if (items.length === 1 && 'run' in items[0]) return items[0].run()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu = { x: box.left, y: box.bottom + 4, anchor: box.height + 8, items }
  }
</script>

<section>
  <div class="between">
    <h2>Integrations</h2>
    <Button icon={Plus} onclick={() => (adding = {})}>Add connection</Button>
  </div>
  <p class="lead">Tools every agent can use. Turning one off here hides it from the agents in this project only</p>
  <div class="rows">
    {#if !hasRoblox && robloxMissing}
      <div class="row">
        <div class="txt"><b>Roblox Studio</b><span>Not connected</span></div>
        {@render installButton()}
      </div>
    {/if}
    {#each servers as s (s.name)}
      {@const result = tests[s.name]}
      {@const signIns = signInItems(s)}
      <div class="row" role="group" aria-label={label(s)} oncontextmenu={(e) => openMenu(e, s)}>
        <div class="txt"><b title={label(s)}>{label(s)}</b>{#if s.plugin}<span use:tip={s.command}>From the {s.plugin} plugin in Claude Code</span>{:else}<span class="mono" use:tip={s.command}>{middle(s.command, 40)}</span>{/if}</div>
        {#if s.roblox && robloxMissing}{@render installButton()}{/if}
        <span class="clis" title={s.clis.map((c) => SHORT_CLI[c]).join(' · ')}>{s.clis.map((c) => SHORT_CLI[c]).join(' · ')}</span>
        {#if s.scope === 'builtin'}
          <span class="built" use:tip={'Fluw starts it for every agent. It stays on'}><Lock size={14} strokeWidth={1.5} />Built in</span>
        {:else}
        <span class="state">
          {#if result === 'testing'}
            <span class="dot"></span>Testing…
          {:else if result}
            <span class="dot" class:good={result.ok} class:bad={!result.ok}></span>
            {#if signIns.length}
              <button class="text signin" title="Sign in to {s.title}" aria-haspopup={signIns.length > 1 ? 'menu' : undefined} onclick={(e) => signIn(e, signIns)}>{result.text}</button>
            {:else}
              <span class="text" use:tip={result.text}>{result.text}</span>
            {/if}
          {:else}
            <span class="dot"></span>Not tested
          {/if}
        </span>
        <Button disabled={result === 'testing'} onclick={() => void testMcp(s)}>Test</Button>
        <Toggle label={s.on ? 'Turn off in this project' : 'Turn on in this project'} pressed={s.on} onclick={() => void setOn(s, !s.on)}>{s.on ? 'On' : 'Off'}</Toggle>
        {/if}
      </div>
    {/each}
    {#if !hasBlender}
      <div class="row">
        <div class="txt"><b>Blender</b><span>Not connected</span></div>
        <Button onclick={() => (adding = { name: 'blender', command: 'uvx blender-mcp' })}>Connect</Button>
      </div>
    {/if}
  </div>
</section>

{#snippet installButton()}
  <Button variant="primary" disabled={!roblox?.launcher || installing} hint={roblox && !roblox.launcher ? STUDIO_MCP_OFF : undefined} onclick={() => void install()}>Install everywhere</Button>
{/snippet}

{#if adding}
  <AddConnection name={adding.name} command={adding.command} {installed} onclose={() => (adding = null)} onsaved={(list) => (servers = list)} />
{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} anchor={menu.anchor} label="Connection actions" onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  .between { display: flex; align-items: center; justify-content: space-between; margin-bottom: 4px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .txt span { display: block; color: var(--t3); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .mono { font-family: var(--font-code); }
  .clis { font: 12px var(--font-code); color: var(--t3); flex: 0 1 104px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .state { font-size: 12px; color: var(--t3); flex: 0 1 104px; min-width: 0; display: inline-flex; align-items: center; gap: 6px; }
  .state .text { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .signin { border: 0; background: transparent; color: inherit; font: inherit; padding: 2px 4px; margin: -2px -4px; border-radius: var(--r-ctl); cursor: pointer; transition: background 120ms cubic-bezier(.22, 1, .36, 1); }
  .signin:hover { background: var(--fill); }
  .signin:focus-visible { outline: none; box-shadow: inset 0 0 0 1px var(--acc); }
  .built { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--t3); flex: 0 1 209px; min-width: 0; justify-content: flex-end; }
  .dot { width: 6px; height: 6px; border-radius: 50%; flex: none; background: var(--fill); }
  .dot.good { background: var(--good); }
  .dot.bad { background: var(--bad); }
  .row :global(.toggle) { width: 32px; margin-right: 0; }
  @container (max-width: 600px) {
    .row { flex-wrap: wrap; row-gap: 8px; }
    .txt { flex-basis: 100%; }
    .clis { flex: 1 1 auto; }
    .built { flex: none; }
  }
</style>

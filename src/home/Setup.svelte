<script lang="ts">
  import { onMount } from 'svelte'
  import { ExternalLink } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Button from '../ui/Button.svelte'
  import { toast } from '../ui/toast.svelte'
  import { openUrl } from '../chat/ipc'
  import { inTauri } from '../lib/ipc'
  import { clisStatus } from '../accounts/ipc'
  import { gitInstalled, robloxMcpInstall, robloxMcpStatus } from '../settings/ipc'
  import { needsSetup, setupItems, type SetupItem } from './setup'

  let items = $state<SetupItem[]>([])
  let connecting = $state(false)

  async function check() {
    try {
      const [clis, git, studio] = await Promise.all([clisStatus(), gitInstalled(), robloxMcpStatus()])
      const has = (provider: string) => clis.some((c) => c.provider === provider && c.installed)
      items = setupItems({ claude: has('claude'), codex: has('codex'), git, studio })
    } catch (e) {
      toast(String(e))
    }
  }

  async function connect() {
    connecting = true
    try {
      await robloxMcpInstall()
      await check()
    } catch (e) {
      toast(String(e))
    } finally {
      connecting = false
    }
  }

  const link = (url: string) => void openUrl(url).catch((e) => toast(String(e)))

  onMount(() => {
    void check()
    if (!inTauri) return
    const off = getCurrentWindow().onFocusChanged(({ payload }) => payload && void check())
    return () => void off.then((stop) => stop())
  })
</script>

{#if needsSetup(items)}
  <section aria-labelledby="setup-title">
    <h2 id="setup-title">Get set up</h2>
    <ul>
      {#each items as item (item.id)}
        <li class="item">
          <span class="dot" class:good={item.done} class:needed={item.needed}></span>
          <span class="name">{item.name}</span>
          <span class="text">{item.text}</span>
          {#if item.connect}
            <Button variant="primary" disabled={connecting} onclick={() => void connect()}>{connecting ? 'Connecting…' : 'Connect'}</Button>
          {:else if item.url && !item.done}
            <Button variant="ghost" icon={ExternalLink} onclick={() => link(item.url!)}>Guide</Button>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  section { width: 100%; padding: 8px; border-radius: var(--r-card); background: var(--surface); }
  h2 { margin: 0; padding: 4px 8px 8px; font: 12px/16px var(--font-ui); color: var(--t3); }
  ul { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 4px; }
  .item { min-height: 36px; display: grid; grid-template-columns: 6px 120px minmax(0, 1fr) auto; align-items: center; gap: 12px; padding: 4px 8px; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--fill); }
  .dot.good { background: var(--good); }
  .dot.needed { background: var(--warn); }
  .name { font-weight: 500; white-space: nowrap; }
  .text { font-size: 12px; line-height: 16px; color: var(--t3); }
</style>

<script lang="ts">
  import { onMount } from 'svelte'
  import { ExternalLink, X } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import TerminalView from '../terminal/TerminalView.svelte'
  import { closeTerminal, openTask, type TermTab } from '../terminal/terminals.svelte'
  import { toast } from '../ui/toast.svelte'
  import { openUrl } from '../chat/ipc'
  import { inTauri } from '../lib/ipc'
  import { accountLogin, accountsList, clisStatus, type Account, type Provider } from '../accounts/ipc'
  import { PROVIDER_NAMES } from '../accounts/format'
  import { gitInstalled, robloxMcpInstall, robloxMcpStatus } from '../settings/ipc'
  import { needsSetup, setupItems, type SetupItem } from './setup'

  let items = $state<SetupItem[]>([])
  let connecting = $state(false)
  let signing = $state<{ provider: Provider; tab: TermTab } | null>(null)

  const signedIn = (list: Account[], provider: Provider) => list.some((a) => a.provider === provider && a.loggedIn)

  async function check() {
    try {
      const [clis, list, git, studio] = await Promise.all([clisStatus(), accountsList(), gitInstalled(), robloxMcpStatus()])
      const agent = (provider: Provider) => ({ installed: clis.some((c) => c.provider === provider && c.installed), signedIn: signedIn(list, provider) })
      items = setupItems({ claude: agent('claude'), codex: agent('codex'), git, studio })
      if (signing && (!needsSetup(items) || signedIn(list, signing.provider))) stopSigning()
    } catch (e) {
      toast(String(e))
    }
  }

  async function signIn(provider: Provider) {
    try {
      const login = await accountLogin(provider)
      stopSigning()
      signing = { provider, tab: openTask(login.title, login.line, () => void check()) }
    } catch (e) {
      toast(String(e))
    }
  }

  function stopSigning() {
    if (!signing) return
    const { tab } = signing
    signing = null
    closeTerminal(tab.id)
  }

  $effect(() => {
    const provider = signing?.provider
    if (!provider) return
    const timer = setInterval(() => void accountsList().then((list) => (signedIn(list, provider) ? check() : undefined)).catch(() => {}), 2000)
    return () => clearInterval(timer)
  })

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
          {:else if item.signIn}
            <Button variant="primary" disabled={signing?.provider === item.id} onclick={() => void signIn(item.id as Provider)}>Sign in</Button>
          {:else if item.url && !item.done}
            <Button variant="ghost" icon={ExternalLink} onclick={() => link(item.url!)}>Guide</Button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if signing}
      <div class="signin">
        <div class="bar">
          <span class="name">Sign in to {PROVIDER_NAMES[signing.provider]}</span>
          <span class="text">Finish in your browser. This closes once you're signed in</span>
          <IconButton icon={X} label="Cancel sign-in" size={28} onclick={stopSigning} />
        </div>
        <div class="term"><TerminalView tab={signing.tab} visible /></div>
      </div>
    {/if}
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
  .signin { margin-top: 4px; display: flex; flex-direction: column; }
  .bar { min-height: 36px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px; padding: 4px 4px 4px 26px; }
  .term { height: 240px; display: flex; flex-direction: column; }
</style>

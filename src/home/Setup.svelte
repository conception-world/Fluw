<script lang="ts">
  import { onMount } from 'svelte'
  import { Download, ExternalLink } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Button from '../ui/Button.svelte'
  import AgentTask from '../accounts/AgentTask.svelte'
  import { toast } from '../ui/toast.svelte'
  import { openUrl } from '../chat/ipc'
  import { inTauri } from '../lib/ipc'
  import { accountsList, clisStatus, type Account, type Cli, type Provider } from '../accounts/ipc'
  import { maskEmail } from '../accounts/format'
  import { agentTask, startInstall, startSignIn } from '../accounts/task.svelte'
  import { gitInstalled, robloxMcpInstall, robloxMcpStatus } from '../settings/ipc'
  import { yeetPluginInstalled } from '../yeet/ipc'
  import { installPlugin } from '../yeet/plugin'
  import { needsSetup, setupItems, setupLeft, type SetupItem } from './setup'

  const HIDDEN = 'fluw.setup.hidden'
  const WHERE = 'home'

  let items = $state<SetupItem[]>([])
  let clis = $state<Cli[]>([])
  let busy = $state<string | null>(null)
  let hidden = $state(localStorage.getItem(HIDDEN) === '1')

  const needed = $derived(needsSetup(items))
  const shown = $derived(needed || (setupLeft(items) && !hidden))

  const primary = (list: Account[], provider: Provider) => list.find((a) => a.provider === provider && a.loggedIn)

  async function check() {
    try {
      const [found, list, git, studio, yeet] = await Promise.all([clisStatus(), accountsList(), gitInstalled(), robloxMcpStatus(), yeetPluginInstalled()])
      clis = found
      const agent = (provider: Provider) => {
        const cli = found.find((c) => c.provider === provider)
        const account = primary(list, provider)
        return { installed: !!cli?.installed, signedIn: !!account, canInstall: !!cli?.installCall, who: account ? [maskEmail(account.email), account.plan].filter(Boolean).join(' · ') : undefined }
      }
      items = setupItems({ claude: agent('claude'), codex: agent('codex'), git, studio, yeet })
    } catch (e) {
      toast(String(e))
    }
  }

  async function run(item: SetupItem) {
    const action = item.action
    if (!action) return
    const provider = item.id as Provider
    if (action.kind === 'link') return void openUrl(action.url).catch((e) => toast(String(e)))
    if (action.kind === 'install') {
      const cli = clis.find((c) => c.provider === provider)
      if (cli) startInstall(cli, WHERE, () => void check())
      return
    }
    if (action.kind === 'signIn') return void startSignIn(provider, provider, WHERE, () => void check()).catch((e) => toast(String(e)))
    busy = item.id
    try {
      if (action.kind === 'connect') await robloxMcpInstall()
      else await installPlugin()
      await check()
    } catch (e) {
      toast(String(e))
    } finally {
      busy = null
    }
  }

  function label(item: SetupItem): string {
    const action = item.action!
    if (action.kind === 'link') return action.label
    if (busy === item.id) return action.kind === 'connect' ? 'Connecting…' : 'Installing…'
    return { install: 'Install', signIn: 'Sign in', connect: 'Connect', plugin: 'Install plugin' }[action.kind]
  }

  const running = (item: SetupItem) => agentTask.current?.where === WHERE && agentTask.current.provider === item.id

  function hide() {
    hidden = true
    localStorage.setItem(HIDDEN, '1')
  }

  onMount(() => {
    void check()
    if (!inTauri) return
    const off = getCurrentWindow().onFocusChanged(({ payload }) => payload && void check())
    return () => void off.then((stop) => stop())
  })
</script>

{#if shown}
  <section aria-labelledby="setup-title">
    <div class="head">
      <h2 id="setup-title">{needed ? 'Get set up' : 'Optional setup'}</h2>
      {#if !needed}<Button variant="ghost" onclick={hide}>Hide</Button>{/if}
    </div>
    <ul>
      {#each items as item (item.id)}
        <li class="item">
          <span class="dot" class:good={item.done} class:needed={item.needed}></span>
          <span class="name">{item.name}</span>
          <span class="text">{item.text}</span>
          {#if item.action}
            <Button
              variant={item.action.kind === 'link' ? 'ghost' : 'primary'}
              icon={item.action.kind === 'link' ? ExternalLink : item.action.kind === 'install' || item.action.kind === 'plugin' ? Download : undefined}
              disabled={busy === item.id || running(item)}
              onclick={() => void run(item)}>{label(item)}</Button
            >
          {/if}
        </li>
      {/each}
    </ul>
    <AgentTask where={WHERE} />
  </section>
{/if}

<style>
  section { width: 100%; padding: 8px; border-radius: var(--r-card); background: var(--surface); }
  .head { display: flex; align-items: center; justify-content: space-between; min-height: 28px; padding: 0 0 4px 8px; }
  h2 { margin: 0; font: 12px/16px var(--font-ui); color: var(--t3); }
  ul { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 4px; }
  .item { min-height: 36px; display: grid; grid-template-columns: 6px 120px minmax(0, 1fr) auto; align-items: center; gap: 12px; padding: 4px 8px; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--fill); }
  .dot.good { background: var(--good); }
  .dot.needed { background: var(--warn); }
  .name { font-weight: 500; white-space: nowrap; }
  .text { font-size: 12px; line-height: 16px; color: var(--t3); }
</style>

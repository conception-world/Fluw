<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { Download, ExternalLink, GripVertical, Plus } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import Pick from './Pick.svelte'
  import AgentTask from '../accounts/AgentTask.svelte'
  import { agentTask, startInstall } from '../accounts/task.svelte'
  import { agentStep } from '../home/setup'
  import { confirm } from '../ui/confirm.svelte'
  import type { MenuItem } from '../lib/menu'
  import { currentMeta } from '../chat/state.svelte'
  import { accounts, addAccount, moveAccount, ofProvider, readUsage, refreshClis, removeAccount, renameAccount, runInTerminal, afterTerminal, signIn } from '../accounts/accounts.svelte'
  import { PROVIDER_NAMES, bar, inUseId, maskEmail, newer, parsePercent, pickWindow, rowStates, stateText, FIVE_KEYS, WEEK_KEYS } from '../accounts/format'
  import type { Account, Cli, Provider } from '../accounts/ipc'
  import { saveSettings, settings } from './store.svelte'
  import { openUrl } from '../chat/ipc'
  import { toast } from '../ui/toast.svelte'

  const PROVIDERS: Provider[] = ['claude', 'codex']
  const OUT_LABELS = { free: 'Continue on free models', wait: 'Wait for the next reset' } as const

  let now = $state(Math.floor(Date.now() / 1000))
  let renaming = $state<string | null>(null)
  let draft = $state('')
  let adding = $state<Provider | null>(null)
  let newLabel = $state('')
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)
  let dragging = $state<string | null>(null)
  let over = $state<string | null>(null)
  let hints = $state({ fiveHour: '', weekly: '' })

  const cliOf = (provider: Provider): Cli | undefined => accounts.clis.find((c) => c.provider === provider)
  const chat = $derived(currentMeta() as { operator?: string; account?: string | null } | null)

  onMount(() => {
    void readUsage(false)
    void refreshClis()
    const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 15_000)
    return () => clearInterval(timer)
  })

  function meta(cli: Cli | undefined): string {
    if (!cli) return ''
    if (!cli.installed) return 'Not installed'
    if (cli.latest && newer(cli.latest, cli.version)) return `${cli.version} · ${cli.latest} available`
    return cli.latest ? `${cli.version} · up to date` : (cli.version ?? '')
  }

  const canUpdate = (cli: Cli | undefined) => !!cli?.installed && !!cli.updateCall && newer(cli.latest, cli.version)

  function runCli(provider: Provider, line: string, verb: string) {
    runInTerminal(`${verb} · ${PROVIDER_NAMES[provider]}`, line, afterTerminal)
  }

  async function startRename(account: Account) {
    renaming = account.id
    draft = account.label
    await tick()
    const input = document.querySelector<HTMLInputElement>('.rename')
    input?.focus()
    input?.select()
  }

  async function finishRename(save: boolean) {
    const id = renaming
    if (id === null) return
    renaming = null
    const current = accounts.list.find((a) => a.id === id)
    if (save && current && draft.trim() && draft.trim() !== current.label) await renameAccount(id, draft)
  }

  async function startAdd(provider: Provider) {
    adding = provider
    newLabel = ''
    await tick()
    document.querySelector<HTMLInputElement>('.add-input')?.focus()
  }

  async function finishAdd() {
    const provider = adding
    const label = newLabel.trim()
    if (!provider || !label) return
    if (await addAccount(provider, label)) adding = null
  }

  async function remove(account: Account) {
    const ok = await confirm({ title: `Remove ${account.label}`, text: `Fluw forgets this ${PROVIDER_NAMES[account.provider]} account and deletes its sign-in from this computer. Your plan itself isn't affected`, ok: 'Remove' })
    if (ok) await removeAccount(account.id)
  }

  function shift(account: Account, by: -1 | 1) {
    const ids = ofProvider(account.provider).map((a) => a.id)
    const at = ids.indexOf(account.id)
    const to = at + by
    if (to < 0 || to >= ids.length) return
    ids.splice(at, 1)
    ids.splice(to, 0, account.id)
    void moveAccount(account.provider, ids)
  }

  function openMenu(e: MouseEvent, account: Account) {
    e.preventDefault()
    const own = ofProvider(account.provider)
    const at = own.findIndex((a) => a.id === account.id)
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'Rename', run: () => void startRename(account) },
        { label: 'Sign in again', run: () => void signIn(account.id) },
        { label: 'Move up', disabled: at === 0, run: () => shift(account, -1) },
        { label: 'Move down', disabled: at === own.length - 1, run: () => shift(account, 1) },
        { separator: true },
        { label: 'Remove', disabled: account.primary, run: () => void remove(account) },
      ],
    }
  }

  function drop(target: Account) {
    const id = dragging
    dragging = over = null
    if (!id || id === target.id) return
    const dragged = accounts.list.find((a) => a.id === id)
    if (!dragged || dragged.provider !== target.provider) return
    const ids = ofProvider(target.provider).map((a) => a.id).filter((x) => x !== id)
    ids.splice(ids.indexOf(target.id), 0, id)
    void moveAccount(target.provider, ids)
  }

  async function commitPercent(key: 'fiveHour' | 'weekly', text: string, input: HTMLInputElement) {
    const value = parsePercent(text)
    if (value === null) {
      hints[key] = 'Enter a value from 50% to 100%'
      input.value = `${settings.value.switchAt[key]}%`
      return
    }
    hints[key] = ''
    if (value !== settings.value.switchAt[key]) await saveSettings((s) => ({ ...s, switchAt: { ...s.switchAt, [key]: value } }))
    input.value = `${settings.value.switchAt[key]}%`
  }

  const unreadable = (account: Account) => account.loggedIn && account.readAt > 0 && !account.windows.length
  const subline = (account: Account) =>
    [maskEmail(account.email), account.plan, unreadable(account) ? 'usage unavailable' : ''].filter(Boolean).join(' · ') || (account.loggedIn ? 'Reading plan…' : agentTask.current?.account === account.id ? 'Finish signing in above' : 'Not signed in')
</script>

<section>
  <h2>Accounts</h2>
  <p class="lead">Fluw uses the first account until it hits a limit, then moves to the next one. Drag to change the order</p>

  {#each PROVIDERS as provider (provider)}
    {@const cli = cliOf(provider)}
    {@const own = ofProvider(provider)}
    {@const states = rowStates(own, inUseId(accounts.list, provider, chat), settings.value, now)}
    {@const where = `settings:${provider}`}
    {@const busy = agentTask.current?.where === where}
    {@const step = cli && !(cli.installed && own.some((a) => a.loggedIn)) ? agentStep({ installed: cli.installed, signedIn: false, canInstall: !!cli.installCall }, provider) : null}
    <div class="card">
      <div class="head">
        <span class="name">{PROVIDER_NAMES[provider]}</span>
        <span class="meta">{meta(cli)}</span>
        <div class="right">
          {#if step?.action?.kind === 'link'}
            {@const link = step.action}
            <Button variant="primary" icon={ExternalLink} onclick={() => void openUrl(link.url).catch((e) => toast(String(e)))}>{link.label}</Button>
          {:else if cli && step?.action?.kind === 'install'}
            <Button variant="primary" icon={Download} disabled={busy} onclick={() => startInstall(cli, where, afterTerminal)}>Install</Button>
          {:else if step?.action?.kind === 'signIn' && own[0]}
            <Button variant="primary" disabled={busy} onclick={() => void signIn(own[0].id)}>Sign in</Button>
          {:else}
            {#if cli && canUpdate(cli)}
              <Button variant="ghost" icon={Download} onclick={() => runCli(provider, cli.updateCall!, 'Update')}>Update</Button>
            {/if}
            <Button variant="ghost" icon={Plus} onclick={() => void startAdd(provider)}>Sign in another account</Button>
          {/if}
        </div>
      </div>
      {#if step}<p class="hint">{step.text}</p>{/if}
      <div class="slot"><AgentTask {where} /></div>

      {#each own as account, i (account.id)}
        {@const five = bar(pickWindow(account, FIVE_KEYS), now)}
        {@const week = bar(pickWindow(account, WEEK_KEYS), now)}
        {@const state = states.get(account.id) ?? { kind: 'idle' as const }}
        <div
          class="acct"
          class:over={over === account.id && dragging !== account.id}
          role="row"
          tabindex="-1"
          draggable={renaming !== account.id}
          ondragstart={(e) => {
            dragging = account.id
            e.dataTransfer?.setData('text/plain', account.id)
          }}
          ondragover={(e) => {
            if (dragging) {
              e.preventDefault()
              over = account.id
            }
          }}
          ondragleave={() => over === account.id && (over = null)}
          ondrop={(e) => {
            e.preventDefault()
            drop(account)
          }}
          ondragend={() => (dragging = over = null)}
          oncontextmenu={(e) => openMenu(e, account)}
          ondblclick={() => void startRename(account)}
        >
          <GripVertical class="grip" size={16} strokeWidth={1.5} />
          <span class="rank">{i + 1}</span>
          <div class="who">
            {#if renaming === account.id}
              <input
                class="rename"
                aria-label="Account name"
                maxlength="32"
                bind:value={draft}
                onblur={() => void finishRename(true)}
                ondblclick={(e) => e.stopPropagation()}
                onkeydown={(e) => {
                  e.stopPropagation()
                  if (e.key === 'Enter') void finishRename(true)
                  else if (e.key === 'Escape') void finishRename(false)
                }}
              />
            {:else}
              <b title={account.label}>{account.label}</b>
            {/if}
            <span title={subline(account)}>{subline(account)}</span>
          </div>
          {#if account.loggedIn}
            <div class="meter five">
              <div class="lbl"><span>5h</span><span>{five.text}</span></div>
              <div class="bar"><i class:hi={five.warn} style:width="{five.percent}%"></i></div>
            </div>
            <div class="meter week">
              <div class="lbl"><span>week</span><span>{week.text}</span></div>
              <div class="bar"><i class:hi={week.warn} style:width="{week.percent}%"></i></div>
            </div>
          {:else}
            <div class="meter five"></div>
            <div class="meter week"></div>
          {/if}
          {#if agentTask.current?.account === account.id}
            <span class="state">Signing in…</span>
          {:else if state.kind === 'signin'}
            <button class="state signin" onclick={() => void signIn(account.id)}>Sign in</button>
          {:else}
            <span class="state" class:live={state.kind === 'use'} class:out={state.kind === 'limit'}>
              {#if state.kind === 'use'}<span class="dot"></span>{/if}{stateText(state)}
            </span>
          {/if}
        </div>
      {/each}

      {#if adding === provider}
        <div class="adder">
          <input
            class="add-input"
            placeholder="Name this account, like Work"
            aria-label="Account name"
            maxlength="32"
            bind:value={newLabel}
            onkeydown={(e) => {
              e.stopPropagation()
              if (e.key === 'Enter') void finishAdd()
              else if (e.key === 'Escape') adding = null
            }}
          />
          <Button variant="primary" disabled={!newLabel.trim()} hint="Name the account first" onclick={() => void finishAdd()}>Continue</Button>
          <Button variant="ghost" onclick={() => (adding = null)}>Cancel</Button>
        </div>
      {/if}
    </div>
  {/each}

  <div class="rows">
    <div class="row">
      <div class="txt"><b>Switch at</b><span>{hints.fiveHour || hints.weekly || 'How full the limit gets before Fluw moves to the next account'}</span></div>
      <span class="t3">5h</span>
      <input
        class="num"
        class:bad={!!hints.fiveHour}
        aria-label="Switch at, 5 hour limit"
        value="{settings.value.switchAt.fiveHour}%"
        onblur={(e) => void commitPercent('fiveHour', e.currentTarget.value, e.currentTarget)}
        onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
      />
      <span class="t3">week</span>
      <input
        class="num"
        class:bad={!!hints.weekly}
        aria-label="Switch at, weekly limit"
        value="{settings.value.switchAt.weekly}%"
        onblur={(e) => void commitPercent('weekly', e.currentTarget.value, e.currentTarget)}
        onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
      />
    </div>
    <div class="row">
      <div class="txt"><b>When every account is at its limit</b><span>Back to the paid account as soon as one renews</span></div>
      <Pick
        label="When every account is at its limit"
        text={OUT_LABELS[settings.value.whenAllOut]}
        items={(['free', 'wait'] as const).map((value) => ({ label: OUT_LABELS[value], checked: settings.value.whenAllOut === value, run: () => void saveSettings((s) => ({ ...s, whenAllOut: value })) }))}
      />
    </div>
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Account actions" onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .card { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; margin-bottom: 12px; }
  .head { display: flex; align-items: center; gap: 10px; padding: 8px 16px 4px; }
  .name { font-weight: 500; }
  .meta { font: 12px var(--font-code); color: var(--t3); }
  .hint { margin: 0; padding: 0 16px 4px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .slot:has(:global(.task)) { padding: 0 12px 8px; }
  .right { margin-left: auto; display: flex; gap: 8px; align-items: center; }
  .acct { display: grid; grid-template-columns: 16px 20px minmax(0, 1fr) 168px 168px 96px; align-items: center; gap: 12px; height: 52px; padding: 0 16px 0 10px; border-radius: var(--r-ctl); margin: 0 6px; transition: background-color var(--fast) var(--ease); }
  .acct:hover { background: var(--hair); }
  .acct.over { background: var(--fill); }
  .acct :global(.grip) { color: var(--t3); cursor: grab; opacity: .6; }
  .rank { font: 12px var(--font-code); color: var(--t3); text-align: right; }
  .who { min-width: 0; }
  .who b { font-weight: 500; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who span { display: block; font: 12px var(--font-code); color: var(--t3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rename { width: 100%; height: 22px; padding: 0 4px; border: 0; border-radius: var(--r-key); background: var(--well); color: var(--t1); font: inherit; outline: none; box-shadow: inset 0 0 0 1px var(--acc); }
  .state { font-size: 12px; text-align: right; color: var(--t3); display: inline-flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .state.live { color: var(--acc-t); }
  .state.out { color: var(--warn); }
  .state.signin { height: 28px; padding: 0 10px; border: 0; border-radius: var(--r-ctl); background: none; color: var(--acc-t); cursor: pointer; justify-self: end; }
  .state.signin:hover { background: var(--fill); }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--acc); flex: none; }
  .meter { display: flex; flex-direction: column; gap: 4px; }
  .lbl { display: flex; justify-content: space-between; font: 11px/14px var(--font-code); color: var(--t3); font-variant-numeric: tabular-nums; }
  .bar { height: 4px; border-radius: 2px; background: var(--fill); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 2px; background: var(--t2); transition: width var(--menu) var(--ease); }
  .bar i.hi { background: var(--warn); }
  .adder { display: flex; align-items: center; gap: 8px; margin: 2px 6px 6px; padding: 0 10px; }
  .add-input { flex: 1; height: 32px; padding: 0 10px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: inherit; outline: none; box-shadow: inset 0 0 0 1px var(--hair); }
  .add-input:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .t3 { color: var(--t3); }
  .num { height: 28px; width: 72px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: 12px var(--font-code); font-variant-numeric: tabular-nums; text-align: right; padding: 0 10px; box-shadow: inset 0 0 0 1px var(--hair); outline: none; }
  .num:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .num.bad { box-shadow: inset 0 0 0 1px var(--warn); }
  @container (max-width: 600px) {
    .acct { grid-template-columns: 16px 20px minmax(0, 1fr) minmax(0, 1fr) auto; height: auto; min-height: 52px; padding-block: 8px; row-gap: 8px; }
    .who { grid-column: 3 / 5; grid-row: 1; }
    .state { grid-column: 5; grid-row: 1; }
    .five { grid-column: 3; grid-row: 2; }
    .week { grid-column: 4; grid-row: 2; }
    .row { flex-wrap: wrap; }
    .row .txt { flex-basis: 100%; }
  }
</style>

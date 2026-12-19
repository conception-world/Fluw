<script lang="ts">
  import { onMount } from 'svelte'
  import { currentMeta } from '../chat/state.svelte'
  import { accounts, ofProvider, readUsage } from '../accounts/accounts.svelte'
  import { costDays, type UsageDay } from '../accounts/ipc'
  import { FIVE_KEYS, PROVIDER_NAMES, WEEK_KEYS, bar, chipAccount, dayBars, inUseId, pickWindow, rowStates, stateText, usd } from '../accounts/format'
  import type { Provider } from '../accounts/ipc'
  import { settings } from '../settings/store.svelte'

  const PROVIDERS: Provider[] = ['claude', 'codex']

  let open = $state(false)
  let days = $state<UsageDay[]>([])
  let now = $state(Math.floor(Date.now() / 1000))
  let root = $state<HTMLDivElement>()
  let left = $state(0)

  const chat = $derived(currentMeta() as { operator?: string; account?: string | null } | null)
  const account = $derived(chipAccount(accounts.list, chat))
  const five = $derived(account ? bar(pickWindow(account, FIVE_KEYS), now) : null)
  const bars = $derived(dayBars(days))

  onMount(() => {
    const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 15_000)
    return () => clearInterval(timer)
  })

  $effect(() => {
    if (!open) return
    void readUsage(false)
    void costDays().then((d) => (days = d))
    const away = (e: PointerEvent) => {
      if (!root?.contains(e.target as Node)) open = false
    }
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') open = false
    }
    addEventListener('pointerdown', away, true)
    addEventListener('keydown', key)
    addEventListener('blur', close)
    return () => {
      removeEventListener('pointerdown', away, true)
      removeEventListener('keydown', key)
      removeEventListener('blur', close)
    }
  })

  const close = () => (open = false)
</script>

{#if account && five}
  <div class="wrap" bind:this={root}>
    <button
      class="usage"
      class:on={open}
      aria-haspopup="dialog"
      aria-expanded={open}
      aria-label="5h usage {five.percent}%"
      title="5h usage {five.percent}%"
      onclick={() => {
        left = root?.getBoundingClientRect().left ?? 0
        open = !open
      }}
    >
      <span class="mini"><i class:hi={five.percent >= 90} style:width="{five.percent}%"></i></span>
      <span class="label">5h {five.percent}%</span>
    </button>

    {#if open}
      <div class="pop" role="dialog" aria-label="Usage" style:--left="{left}px">
        {#each PROVIDERS as provider, p (provider)}
          {@const own = ofProvider(provider).filter((a) => a.loggedIn)}
          {#if own.length}
            {@const states = rowStates(own, inUseId(accounts.list, provider, chat), settings.value, now)}
            <h3 class:gap={p > 0}>{PROVIDER_NAMES[provider]}</h3>
            {#each own as a (a.id)}
              {@const state = states.get(a.id) ?? { kind: 'idle' as const }}
              {@const f = bar(pickWindow(a, FIVE_KEYS), now)}
              {@const w = bar(pickWindow(a, WEEK_KEYS), now)}
              <div class="acct">
                <div>
                  <b title={a.label}>{a.label}</b>
                  <span class="s" title={[stateText(state), a.plan].filter(Boolean).join(' · ')}>{[stateText(state), a.plan].filter(Boolean).join(' · ')}</span>
                </div>
                <div class="meter">
                  <div class="lbl"><span>5h</span><span>{f.text}</span></div>
                  <div class="bar"><i class:hi={f.warn} style:width="{f.percent}%"></i></div>
                </div>
                <div class="meter">
                  <div class="lbl"><span>week</span><span>{w.text}</span></div>
                  <div class="bar"><i class:hi={w.warn} style:width="{w.percent}%"></i></div>
                </div>
              </div>
            {/each}
          {/if}
        {/each}
        <div class="sep"></div>
        <div class="cost"><span class="big">{usd(days.at(-1)?.usd ?? 0)}</span><span class="t3">today, at API prices</span></div>
        <div class="days">
          {#each bars as b (b.label)}
            <div><i class:today={b.today} style:height="{b.percent}%"></i><span>{b.label}</span></div>
          {/each}
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .wrap { position: relative; }
  .usage { display: flex; align-items: center; gap: 8px; height: 28px; padding: 0 8px; border-radius: var(--r-ctl); font: 12px var(--font-code); color: var(--t2); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .usage:hover, .usage.on { background: var(--surface); color: var(--t1); }
  .mini { width: 32px; height: 4px; border-radius: 2px; background: var(--fill); overflow: hidden; }
  .mini i { display: block; height: 100%; background: var(--t2); border-radius: 2px; }
  .mini i.hi { background: var(--warn); }
  .label { white-space: nowrap; }
  @container (max-width: 640px) {
    .usage { gap: 0; }
    .label { display: none; }
  }
  .pop { position: fixed; top: 44px; left: clamp(8px, var(--left), calc(100vw - min(440px, 100vw - 16px) - 8px)); width: min(440px, calc(100vw - 16px)); max-height: calc(100vh - 56px); overflow: auto; overscroll-behavior: contain; border-radius: 12px; background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair), 0 12px 32px rgba(0, 0, 0, .45); padding: 12px 16px 16px; z-index: 20; cursor: default; }
  h3 { margin: 4px 0 8px; font-size: 12px; line-height: 16px; font-weight: 500; color: var(--t3); }
  h3:first-child { margin-top: 0; }
  h3.gap { margin-top: 12px; }
  .acct { display: grid; grid-template-columns: minmax(0, 1fr) 120px 120px; gap: 12px; align-items: center; min-height: 40px; }
  .acct b { font-weight: 500; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .s { display: block; font: 12px var(--font-code); color: var(--t3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meter { display: flex; flex-direction: column; gap: 4px; }
  .lbl { display: flex; justify-content: space-between; font: 11px/14px var(--font-code); color: var(--t3); font-variant-numeric: tabular-nums; }
  .bar { height: 4px; border-radius: 2px; background: var(--fill); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 2px; background: var(--t2); }
  .bar i.hi { background: var(--warn); }
  .sep { height: 1px; background: var(--hair); margin: 12px 0; }
  .cost { display: flex; align-items: baseline; gap: 8px; margin-bottom: 12px; }
  .big { font: 500 20px/28px var(--font-code); }
  .t3 { color: var(--t3); }
  .days { display: grid; grid-template-columns: repeat(7, 1fr); gap: 8px; align-items: end; height: 64px; }
  .days div { display: flex; flex-direction: column; align-items: center; gap: 4px; height: 100%; justify-content: flex-end; }
  .days i { display: block; width: 100%; border-radius: 3px; background: var(--fill); min-height: 2px; }
  .days i.today { background: var(--acc); }
  .days span { font: 11px/14px var(--font-code); color: var(--t3); }
</style>

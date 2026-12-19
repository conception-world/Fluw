<script lang="ts">
  import { ArrowUp, Bot, ChevronDown, SlidersHorizontal, Cpu, Gauge, Hand, ListChecks, Lock, LockOpen, Moon, Network, Paperclip, Pencil, Rocket, Sparkles, Square, Waypoints } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { onMount, tick } from 'svelte'
  import { tip } from '../ui/tip'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import AgentsPanel from './AgentsPanel.svelte'
  import AutoChip from './AutoChip.svelte'
  import { auto, chooseAuto, chooseManual, isAuto } from '../agent/auto.svelte'
  import { picks } from '../agent/auto'
  import ContextRing from './ContextRing.svelte'
  import { chats, conv } from './state.svelte'
  import { chatSet, chatUnlockStudio } from './ipc'
  import { chatSetOperator, codexModels, effortsOf, installedClis, modelsOf, operatorItems, operatorTip, type OperatorId } from './operator'
  import { confirm } from '../ui/confirm.svelte'
  import { studio } from '../studio/studio.svelte'
  import { MODES, UNLOCK_WARNING, capitalize, contextShare, effortTip, effortsFor, lockTip, modeTip, modelTip, sendButton, tasksTip } from './composer'
  import { MODE_LABEL } from './reduce'
  import { modelLabel } from './text'
  import type { ChatMeta, Mode } from './types'
  import { free, loadModels } from '../free/free.svelte'
  import ModelPicker from '../free/ModelPicker.svelte'
  import { freeModelLabel, menuModels, missingHint } from '../free/models'
  import { settings } from '../settings/store.svelte'

  let {
    meta,
    running,
    moon,
    onattach,
    onsend,
    onstop,
    onmoon,
  }: { meta: ChatMeta; running: boolean; moon: boolean; onattach: () => void; onsend: () => void; onstop: () => void; onmoon: () => void } = $props()

  const button = $derived(sendButton(moon, running, settings.value.night.start))

  let menu = $state<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null)

  const MODE_ICON = { default: Hand, acceptEdits: Pencil, plan: ListChecks, auto: Sparkles }
  const shownModels = $derived(modelsOf(meta.operator, chats.models, chats.codexModels))
  const efforts = $derived(effortsOf(meta.operator, meta.model, shownModels, effortsFor(meta.model, chats.models)))
  $effect(() => {
    const account = meta.account ?? ''
    if (meta.operator !== 'codex' || (chats.codexModels.length && chats.codexFor === account)) return
    chats.codexFor = account
    codexModels(meta.id).then((list) => (chats.codexModels = list)).catch((e) => toast(String(e)))
  })
  const isFree = $derived(meta.operator === 'free')
  const freeCurrent = $derived(meta.fallback ? '' : meta.model)
  let picking = $state(false)
  $effect(() => {
    if (isFree) void loadModels()
  })
  const ModeIcon = $derived(MODE_ICON[meta.mode])
  const share = $derived(contextShare(meta.contextTokens, meta.contextWindow))
  const agents = $derived(conv.value.agents)
  let agentsButton = $state<HTMLButtonElement>()
  let showAgents = $state(false)
  $effect(() => {
    if (!agents.length) showAgents = false
  })
  const tasks = $derived(conv.value.tasks)

  const set = (what: string, value: unknown) => void chatSet(meta.id, what, value).catch((e) => toast(String(e)))

  const lock = $derived(lockTip(studio.place, meta.studioFree, meta.operator))

  async function toggleLock() {
    if (meta.operator === 'codex') return
    const free = !meta.studioFree
    if (free && !(await confirm({ title: 'Unlock Studio', text: UNLOCK_WARNING, ok: 'Unlock' }))) return
    chatUnlockStudio(meta.id, free).catch((e) => toast(String(e)))
  }

  let closed = { label: '', at: 0 }

  function open(el: HTMLElement, label: string, items: MenuItem[]) {
    if (closed.label === label && performance.now() - closed.at < 300) return
    const r = el.getBoundingClientRect()
    menu = { x: r.left, y: r.top - 4, label, items }
  }

  const autoOn = $derived(isAuto(meta))

  const switchOperator = (to: OperatorId) => {
    const leave = autoOn ? chooseManual(meta.id) : Promise.resolve()
    leave
      .then(() => (to === meta.operator ? undefined : chatSetOperator(meta.id, to, null, null)))
      .catch((e) => toast(String(e)))
  }

  async function operator(target: HTMLElement) {
    const installed = await installedClis()
    open(target, 'Operator', [
      { label: 'Auto', checked: autoOn, run: () => void chooseAuto(meta.id, picks(auto.draft, auto.rules, auto.installed)[0]).catch((e) => toast(String(e))) },
      ...operatorItems(installed).map((o) => ({
        label: o.label,
        checked: !autoOn && meta.operator === o.id,
        disabled: o.disabled,
        hint: o.hint,
        run: () => switchOperator(o.id),
      })),
    ])
  }

  function freeModels(target: HTMLElement) {
    void loadModels()
    open(target, 'Model', [
      { label: 'Auto', checked: !freeCurrent, run: () => set('model', '') },
      ...menuModels(settings.value.freeFavorites, free.models, freeCurrent).map((m) => ({
        label: m.name,
        checked: freeCurrent === m.id,
        disabled: !m.available,
        hint: m.available ? undefined : missingHint(m),
        run: () => set('model', m.id),
      })),
      { separator: true as const },
      { label: 'All models…', run: () => (picking = true) },
    ])
  }

  const models = (el: HTMLElement) =>
    open(el, 'Model', [
      { label: 'Default', checked: !meta.model, run: () => set('model', '') },
      ...shownModels.map((m) => ({ label: m.displayName, checked: meta.model === m.value, run: () => set('model', m.value) })),
    ])

  const effort = (el: HTMLElement) =>
    open(el, 'Effort', [
      { label: 'Default', checked: !meta.effort, run: () => set('effort', '') },
      ...efforts.map((v) => ({ label: capitalize(v), checked: meta.effort === v, run: () => set('effort', v) })),
    ])

  let bar = $state<HTMLDivElement>()
  let optionsButton = $state<HTMLButtonElement>()
  let compact = $state(false)

  onMount(() => {
    const host = bar?.closest('section') ?? bar?.parentElement
    if (!host) return
    const observer = new ResizeObserver(() => (compact = host.clientWidth < 480))
    observer.observe(host)
    return () => observer.disconnect()
  })

  function options(el: HTMLElement) {
    const later = (f: (el: HTMLElement) => unknown) => () => void tick().then(() => f(el))
    const modelName = isFree ? freeModelLabel(freeCurrent, free.models) : modelLabel(meta.model, shownModels)
    open(el, 'Options', [
      { label: `Operator: ${autoOn ? 'Auto' : capitalize(meta.operator)}${meta.fallback ? ' (accounts out)' : ''}`, run: later(operator) },
      ...(isFree && meta.fallback ? [] : [{ label: `Model: ${modelName}`, run: later(isFree ? freeModels : models) }]),
      ...(efforts.length && !isFree ? [{ label: `Effort: ${meta.effort ? capitalize(meta.effort) : 'Default'}`, run: later(effort) }] : []),
      { label: `Mode: ${MODE_LABEL[meta.mode]}`, run: later(modes) },
      { separator: true as const },
      ...(meta.operator !== 'codex' ? [{ label: 'Lead', checked: meta.lead, run: () => set('lead', !meta.lead) }] : []),
      { label: 'Queue for tonight', checked: moon, run: onmoon },
      ...(meta.operator === 'claude' ? [{ label: 'Ultracode', checked: meta.ultracode, run: () => set('ultracode', !meta.ultracode) }] : []),
      ...(lock ? [{ label: lock, checked: meta.studioFree, run: () => void toggleLock() }] : []),
    ])
  }

  const modes = (el: HTMLElement) =>
    open(el, 'Mode', MODES.map((m: Mode) => ({ label: MODE_LABEL[m], checked: meta.mode === m, run: () => set('mode', m) })))
</script>

<div class="tools" bind:this={bar}>
  <IconButton icon={Paperclip} label="Attach files" size={28} onclick={onattach} />
  {#if compact}
    <button bind:this={optionsButton} class="options" aria-haspopup="menu" use:tip={'Operator, model, effort, mode and more'} onclick={(e) => options(e.currentTarget as HTMLElement)}><SlidersHorizontal size={14} strokeWidth={1.5} />Options<ChevronDown size={14} strokeWidth={1.5} /></button>
  {:else}
    <IconButton icon={Bot} label={autoOn ? 'Operator: Auto' : operatorTip(meta.operator)} size={28} onclick={(e) => void operator(e.currentTarget as HTMLElement)} />
    {#if autoOn}
      <AutoChip {meta} />
    {/if}
    {#if meta.fallback}
      <span class="out" use:tip={'Every account is at its limit. The chat goes back to it on the first message after the reset'}>Accounts out</span>
    {/if}
    {#if isFree}
      {#if !meta.fallback}
        <IconButton icon={Cpu} label={modelTip(freeModelLabel(freeCurrent, free.models))} size={28} onclick={(e) => freeModels(e.currentTarget as HTMLElement)} />
      {/if}
    {:else}
      <IconButton icon={Cpu} label={modelTip(modelLabel(meta.model, shownModels))} size={28} onclick={(e) => models(e.currentTarget as HTMLElement)} />
    {/if}
    {#if efforts.length && meta.operator !== 'free'}
      <IconButton icon={Gauge} label={effortTip(meta.effort)} size={28} onclick={(e) => effort(e.currentTarget as HTMLElement)} />
    {/if}
    <IconButton icon={ModeIcon} label={modeTip(meta.mode)} size={28} onclick={(e) => modes(e.currentTarget as HTMLElement)} />
    {#if meta.operator !== 'codex'}
      {#if meta.lead}
        <button class="lead" aria-pressed="true" onclick={() => set('lead', false)}><Network size={14} strokeWidth={1.5} />Lead</button>
      {:else}
        <IconButton icon={Network} label="Lead: plan, then split the work across subagents" size={28} onclick={() => set('lead', true)} />
      {/if}
    {/if}
    <button class="moon" class:lit={moon} aria-label="Queue for tonight" aria-pressed={moon} use:tip={'Queue for tonight'} onclick={onmoon}><Moon size={16} strokeWidth={1.5} /></button>
    {#if meta.operator === 'claude'}
      <IconButton icon={Rocket} label="Ultracode" size={28} pressed={meta.ultracode} onclick={() => set('ultracode', !meta.ultracode)} />
    {/if}
    {#if lock}
      <IconButton icon={meta.studioFree ? LockOpen : Lock} label={lock} size={28} pressed={meta.studioFree} onclick={toggleLock} />
    {/if}
  {/if}
  <span class="grow"></span>
  {#if agents.length}
    <button bind:this={agentsButton} class="gauge" aria-expanded={showAgents} use:tip={'Show subagents'} onclick={() => (showAgents = !showAgents)}><span class="live"></span>{agents.length} {agents.length === 1 ? 'agent' : 'agents'}</button>
  {/if}
  {#if tasks.length}
    <span class="gauge" use:tip={tasksTip(tasks)}><Waypoints size={14} strokeWidth={1.5} />{tasks.length} {tasks.length === 1 ? 'task' : 'tasks'}</span>
  {/if}
  {#if share !== null}
    <ContextRing tokens={meta.contextTokens} window={meta.contextWindow} {share} />
  {/if}
  {#if button.kind === 'queue'}
    <button class="send queue" aria-label="Queue for tonight" use:tip={{ text: button.tip, keys: 'Enter' }} onclick={onsend}><Moon size={16} strokeWidth={1.5} />{#if !compact}Queue for tonight{/if}</button>
  {:else if button.kind === 'stop'}
    <button class="send stop" aria-label="Stop" use:tip={button.tip} onclick={onstop}><Square size={12} strokeWidth={0} fill="currentColor" /></button>
  {:else}
    <button class="send" aria-label="Send" use:tip={{ text: button.tip, keys: 'Enter' }} onclick={onsend}><ArrowUp size={16} strokeWidth={1.5} /></button>
  {/if}
</div>

{#if showAgents && agents.length && agentsButton}
  <AgentsPanel {agents} anchor={agentsButton} onclose={() => (showAgents = false)} />
{/if}

{#if picking}
  <ModelPicker
    models={free.models}
    label="All free models"
    current={freeCurrent}
    blocked={(m) => (m.available ? '' : missingHint(m))}
    onpick={(m) => set('model', m.id)}
    onclose={() => (picking = false)}
  />
{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => {
      if (menu) closed = { label: menu.label, at: performance.now() }
      menu = null
    }} />
{/if}

<style>
  .tools { display: flex; align-items: center; gap: 4px; margin-left: -8px; flex: none; min-width: 0; }
  .grow { flex: 1; min-width: 0; }
  .tools > :global(*:not(.grow)) { flex: none; }
  .options { height: 28px; display: inline-flex; align-items: center; gap: 4px; padding: 0 8px; border-radius: var(--r-ctl); font-size: 12px; color: var(--t2); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .options:hover { background: var(--raised); color: var(--t1); }
  .lead {
    height: 28px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    font-size: 12px;
    background: color-mix(in srgb, var(--acc) 16%, transparent);
    color: var(--acc-t);
    transition: background-color var(--fast) var(--ease);
  }
  .lead:hover { background: color-mix(in srgb, var(--acc) 24%, transparent); }
  .out { height: 28px; display: inline-flex; align-items: center; padding: 0 8px; border-radius: var(--r-ctl); font-size: 12px; color: var(--t2); background: var(--fill); }
  .moon {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: var(--r-ctl);
    color: var(--t3);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .moon:hover { background: var(--raised); color: var(--t1); }
  .moon.lit { background: color-mix(in srgb, var(--acc) 16%, transparent); color: var(--acc-t); }
  .moon.lit:hover { background: color-mix(in srgb, var(--acc) 24%, transparent); }
  .send {
    width: 32px;
    height: 32px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 10px;
    background: var(--acc);
    color: var(--on-acc);
    transition: background-color var(--fast) var(--ease), transform .12s var(--ease);
  }
  .send:hover { background: var(--acc-hover); }
  .send:active { transform: scale(.96); }
  .send.queue { width: auto; padding: 0 12px; display: inline-flex; gap: 6px; font-size: 13px; }
  .send.stop { background: var(--bad); color: var(--on-acc); }
  .send.stop:hover { background: var(--bad-hover); }
  .gauge { height: 28px; display: inline-flex; align-items: center; gap: 6px; padding: 0 6px; color: var(--t3); font-size: 12px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  button.gauge { border-radius: var(--r-ctl); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  button.gauge:hover, button.gauge[aria-expanded='true'] { background: var(--fill); color: var(--t2); }
  .live { width: 6px; height: 6px; border-radius: 50%; background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
</style>

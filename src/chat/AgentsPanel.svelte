<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { project } from '../lib/ipc'
  import { agentMeta, shortPaths } from './composer'
  import { elapsed } from './view'
  import type { AgentRun } from './types'

  let { agents, anchor, onclose }: { agents: AgentRun[]; anchor: HTMLElement; onclose: () => void } = $props()

  let el = $state<HTMLDivElement>()
  let now = $state(Date.now())
  const r = $derived(anchor.getBoundingClientRect())

  onMount(() => {
    void tick().then(() => el?.focus())
    const timer = setInterval(() => (now = Date.now()), 1000)
    const away = (e: PointerEvent) => {
      const t = e.target as Node
      if (!el!.contains(t) && !anchor.contains(t)) onclose()
    }
    addEventListener('pointerdown', away, true)
    addEventListener('blur', onclose)
    return () => {
      clearInterval(timer)
      removeEventListener('pointerdown', away, true)
      removeEventListener('blur', onclose)
    }
  })

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return
    e.preventDefault()
    e.stopPropagation()
    onclose()
    anchor.focus()
  }
</script>

<div
  bind:this={el}
  class="panel"
  role="dialog"
  aria-label="Running subagents"
  tabindex="-1"
  style:right="{Math.max(8, innerWidth - r.right)}px"
  style:bottom="{innerHeight - r.top + 4}px"
  {onkeydown}
>
  {#each agents as a (a.id)}
    <div class="agent">
      <div class="head">
        <span class="live"></span>
        <span class="name">{a.type || 'Agent'}</span>
        <span class="desc">{a.description}</span>
        <span class="time">{elapsed(now - a.start)}</span>
      </div>
      <div class="now" title={a.activity}>{a.activity ? shortPaths(a.activity, project ?? '') : 'Starting'}</div>
      {#if agentMeta(a)}<div class="meta">{agentMeta(a)}</div>{/if}
    </div>
  {/each}
</div>

<style>
  .panel {
    position: fixed;
    z-index: 50;
    width: 360px;
    max-width: calc(100vw - 16px);
    max-height: min(50vh, calc(100vh - 16px));
    overflow-y: auto;
    padding: 4px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    outline: none;
    animation: panel-in var(--menu) var(--ease);
  }
  @keyframes panel-in { from { opacity: 0; transform: translateY(4px); } }
  .agent { padding: 8px 12px; display: grid; gap: 2px; }
  .agent + .agent { box-shadow: inset 0 1px 0 var(--hair); }
  .head { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .live { width: 6px; height: 6px; flex: none; border-radius: 50%; background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
  .name { flex: none; color: var(--t1); font-weight: 500; }
  .desc { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t2); }
  .time { flex: none; color: var(--t3); font: 12px/16px var(--font-code); font-variant-numeric: tabular-nums; }
  .now, .meta { padding-left: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .now { color: var(--t2); font: 12px/16px var(--font-code); }
  .meta { color: var(--t3); font-size: 12px; font-variant-numeric: tabular-nums; }
</style>

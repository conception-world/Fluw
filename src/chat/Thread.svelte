<script lang="ts">
  import { ChevronDown, ChevronRight, Network } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Message from './Message.svelte'
  import Welcome from './Welcome.svelte'
  import ToolRow from './ToolRow.svelte'
  import DiffCard from './DiffCard.svelte'
  import Activity from './Activity.svelte'
  import AskCard from './AskCard.svelte'
  import ImagesCard from './ImagesCard.svelte'
  import ModelCard from './ModelCard.svelte'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'
  import { pendingAsk } from './reduce'
  import { untrack } from 'svelte'
  import { chats, conv, currentMeta, send } from './state.svelte'
  import { remember, target } from './scrollmemory'
  import { activity, rows } from './tools'
  import { RESUME_TEXT, blocks, planLeft, planStopped, stepsLabel, turns } from './view'
  import type { Row } from './tools'
  import type { Tool } from './types'

  let { files }: { files: string[] } = $props()

  let root = $state<HTMLDivElement>()
  let folds = $state<Record<number, boolean>>({})
  const c = $derived(conv.value)
  const list = $derived(blocks(rows(c.items)))
  const open = $derived(pendingAsk(c)?.requestId)
  const lastUser = $derived([...c.items].reverse().find((i) => i.kind === 'user'))
  const text = $derived(activity(c))
  const key = (row: Row, i: number) => (row.kind === 'tool' ? row.id : `${row.kind}-${i}`)
  const work = $derived(turns(list))
  const meta = $derived(currentMeta())
  const agent = $derived(meta?.auto ? 'the agent' : meta?.operator === 'codex' ? 'Codex' : meta?.operator === 'free' ? 'the free model' : 'Claude')
  const left = $derived(meta ? planLeft(meta.lead, meta.status, c.todos) : 0)

  let hidden = $state<Record<string, boolean>>({})
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)
  const turnKey = (t: number) => `${chats.current}:${t}`
  const last = $derived(work.turn.at(-1) ?? -1)
  const closed = (t: number) => hidden[turnKey(t)] ?? (t !== last || (!c.working && !open))
  const shut = (bi: number) => list[bi].kind === 'steps' && closed(work.turn[bi])
  const toggle = (t: number) => (hidden[turnKey(t)] = !closed(t))

  $effect(() => {
    const scroller = root?.closest<HTMLElement>('.scroll')
    const id = untrack(() => chats.current)
    if (!scroller || !id) return
    let ready = false
    let frame = 0
    let visible = scroller.clientHeight > 0
    const apply = () => {
      const top = target(id, scroller.scrollHeight)
      if (top !== null) scroller.scrollTop = top
      ready = true
    }
    const onscroll = () => ready && remember(id, scroller.scrollTop, scroller.clientHeight, scroller.scrollHeight)
    const observer = new ResizeObserver(() => {
      const now = scroller.clientHeight > 0
      if (now && !visible) {
        ready = false
        cancelAnimationFrame(frame)
        frame = requestAnimationFrame(apply)
      }
      visible = now
    })
    frame = requestAnimationFrame(apply)
    scroller.addEventListener('scroll', onscroll)
    observer.observe(scroller)
    return () => {
      cancelAnimationFrame(frame)
      scroller.removeEventListener('scroll', onscroll)
      observer.disconnect()
    }
  })

  function setAll(hide: boolean) {
    for (const t of Object.keys(work.first)) hidden[turnKey(Number(t))] = hide
  }

  function context(e: MouseEvent) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, items: [{ label: 'Hide steps in every turn', run: () => setAll(true) }, { label: 'Show steps in every turn', run: () => setAll(false) }] }
  }
</script>

<div class="thread" bind:this={root}>
  {#if !c.items.length && !c.working && !c.live}
    <div class="empty"><Welcome {agent} /></div>
  {/if}
  {#each list as b, bi (b.kind === 'steps' ? `s${bi}` : key(b.row, bi))}
    {@const t = work.turn[bi]}
    {#if work.first[t] === bi}
      <button class="step fold head" class:open={!closed(t)} aria-expanded={!closed(t)} onclick={() => toggle(t)} oncontextmenu={context}>
        {#if closed(t)}<ChevronRight size={14} strokeWidth={1.5} />{:else}<ChevronDown size={14} strokeWidth={1.5} />{/if}{stepsLabel(work.count[t])}
      </button>
    {/if}
    {#if b.kind === 'steps'}
      {#if !shut(bi)}<div class="steps">
        {#each b.rows as row, i (key(row, i))}
          {#if row.kind === 'group'}
            {@const id = bi * 1000 + i}
            <button class="step fold" aria-expanded={!!folds[id]} onclick={() => (folds[id] = !folds[id])}>
              {#if folds[id]}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}{row.label}
            </button>
            {#if folds[id]}
              <div class="inner">{#each row.tools as t (t.id)}<ToolRow tool={t} working={c.working} />{/each}</div>
            {/if}
          {:else if row.kind === 'thinking'}
            <Message item={row} {files} />
          {:else if row.kind === 'tool'}
            <ToolRow tool={row} working={c.working} />
          {/if}
        {/each}
      </div>{/if}
    {:else if b.row.kind === 'tool'}
      <DiffCard tool={b.row as Tool} />
    {:else if b.row.kind === 'user'}
      <Message item={b.row} {files} last={b.row === lastUser} />
    {:else if b.row.kind === 'ask'}
      <AskCard ask={b.row} active={b.row.requestId === open} />
    {:else if b.row.kind === 'present'}
      {#if b.row.model}<ModelCard present={b.row} />{:else}<ImagesCard present={b.row} />{/if}
    {:else if b.row.kind === 'text' || b.row.kind === 'notice'}
      <Message item={b.row} {files} />
    {/if}
  {/each}
  {#if c.live?.thinking}<Message item={{ kind: 'thinking', text: c.live.thinking }} {files} label="Thinking…" />{/if}
  {#if c.live?.text}<Message item={{ kind: 'text', text: c.live.text }} {files} />{/if}
  {#if c.working && text}<Activity {text} since={c.turnStart} />{/if}
  {#if left}
    <div class="stopped">
      <Network size={16} strokeWidth={1.5} />
      <span>{planStopped(left)}</span>
      <Button onclick={() => void send(RESUME_TEXT, [])}>Resume</Button>
    </div>
  {/if}
</div>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Steps" onclose={() => (menu = null)} />
{/if}

<style>
  .thread { max-width: 720px; margin: 0 auto; padding: 16px 24px 24px; display: flex; flex-direction: column; gap: 16px; }
  .steps { display: flex; flex-direction: column; gap: 2px; }
  .step { display: flex; align-items: center; gap: 8px; height: 28px; font-size: 13px; color: var(--t3); border-radius: 6px; }
  .step:hover { color: var(--t2); }
  .head { align-self: flex-start; padding-right: 8px; }
  .head.open { margin-bottom: -12px; }
  .inner { margin-left: 22px; display: flex; flex-direction: column; gap: 2px; }
  .empty { padding-top: 12vh; }
  .stopped { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--t2); }
  .stopped > :global(svg) { color: var(--t3); }
  .stopped span { flex: 1; }
</style>

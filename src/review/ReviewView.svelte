<script lang="ts">
  import { ChevronDown, Ellipsis, X } from '@lucide/svelte'
  import { onDestroy } from 'svelte'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { canSendNow, chats, conv, currentMeta, send } from '../chat/state.svelte'
  import PlayErrors from '../studio/PlayErrors.svelte'
  import { fixText } from '../studio/playtest'
  import { playtest, testFiles } from '../studio/playtest.svelte'
  import CommitBar from './CommitBar.svelte'
  import FileList from './FileList.svelte'
  import Hunks from './Hunks.svelte'
  import { points } from './review'
  import { closeReview, discard, discardAll, review, select, setBase } from './review.svelte'

  onDestroy(() => playtest.cancel())

  let menu = $state<{ x: number; y: number; anchor: number } | null>(null)
  let more = $state<{ x: number; y: number; anchor: number } | null>(null)

  const list = $derived(points(conv.value.items, currentMeta()?.reviewBase ?? null))
  const current = $derived(list.find((p) => p.sha === review.base))
  const files = $derived(review.changes?.files ?? [])
  const change = $derived(files.find((f) => f.path === review.selected))
  const agentBusy = $derived(!canSendNow(currentMeta()?.status))
  const label = $derived(current?.label ?? 'start')

  function pick(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu = { x: r.left, y: r.bottom + 4, anchor: r.height + 8 }
  }

  function openMore(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    more = { x: r.right, y: r.bottom + 4, anchor: r.height + 8 }
  }

  const run = $derived(playtest.run?.chat === chats.current ? playtest.run : null)
  const testing = $derived(run?.phase === 'running')

  async function sendErrors() {
    if (!run) return
    await send(fixText(run.errors), [])
    playtest.dismiss()
    closeReview()
  }

  async function discardEverything() {
    await discardAll({ title: 'Discard all changes?', text: `Files go back to how they were at ${label}`, ok: 'Discard' })
  }

  async function discardFile(path: string) {
    await discard(path, null, { title: 'Discard this file?', text: `${path} goes back to how it was at ${label}`, ok: 'Discard' })
  }
</script>

<div class="review">
  <div class="bar">
    <span class="since">Changes since</span>
    <Button variant="ghost" onclick={pick}>{label}<ChevronDown size={16} strokeWidth={1.5} /></Button>
    <span class="grow"></span>
    <span class="wide">
      {#if testing}
        <span class="step">{run?.step}</span>
        <Button onclick={() => void playtest.stop()}>Stop test</Button>
      {:else}
        <Button keys="Mod+Shift+T" disabled={review.busy} onclick={() => void playtest.start(testFiles())}>Test in Studio</Button>
      {/if}
      <Button disabled={files.length === 0 || review.busy || agentBusy} hint={agentBusy ? 'Stop the agent first' : undefined} onclick={() => void discardEverything()}>Discard all</Button>
    </span>
    <span class="more"><IconButton icon={Ellipsis} label="More" onclick={openMore} /></span>
    <Button variant="primary" disabled={files.length === 0 || review.busy || review.committing || agentBusy} hint={agentBusy ? 'Stop the agent first' : undefined} onclick={() => (review.committing = true)}>Commit</Button>
    <IconButton icon={X} label="Back to chat" keys="Escape" onclick={closeReview} />
  </div>
  {#if review.committing}<CommitBar onclose={() => (review.committing = false)} />{/if}
  {#if run && run.phase !== 'running'}
    <PlayErrors {run} onsend={() => void sendErrors()} onretry={() => void playtest.retry()} ondismiss={() => playtest.dismiss()} />
  {/if}
  {#if review.error}<p class="error">{review.error}</p>{/if}
  {#if files.length === 0}
    <div class="empty">{review.busy || review.error ? '' : `No changes since ${label}`}</div>
  {:else}
    <div class="body">
      <FileList {files} selected={review.selected} onselect={(p) => void select(p)} busy={review.busy} others={review.others} ondiscard={(p) => void discardFile(p)} />
      <Hunks diff={review.diff} {change} ondiscard={(h) => {
          const path = review.selected
          if (!path) return
          if (h === null) void discardFile(path)
          else void discard(path, h)
        }} />
    </div>
  {/if}
</div>

{#if more}
  <Menu
    items={[
      testing
        ? { label: 'Stop test', run: () => void playtest.stop() }
        : { label: 'Test in Studio', keys: 'Mod+Shift+T', disabled: review.busy, run: () => void playtest.start(testFiles()) },
      { label: 'Discard all', disabled: files.length === 0 || review.busy || agentBusy, hint: agentBusy ? 'Stop the agent first' : undefined, run: () => void discardEverything() },
    ]}
    x={more.x}
    y={more.y}
    anchor={more.anchor}
    align="end"
    label="Review actions"
    onclose={() => (more = null)}
  />
{/if}

{#if menu}
  <Menu
    items={list.map((p) => ({ label: p.label, checked: p.sha === review.base, run: () => void setBase(p.sha) }))}
    x={menu.x}
    y={menu.y}
    anchor={menu.anchor}
    label="Compare with"
    onclose={() => (menu = null)}
  />
{/if}

<style>
  .review { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; container-type: inline-size; }
  .bar { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 12px 0 24px; flex: none; min-width: 0; font-size: 13px; }
  .bar > :global(button), .bar > :global(span:not(.grow)) { flex: none; }
  .wide { display: contents; }
  .more { display: none; }
  .since { white-space: nowrap; }
  .since { color: var(--t2); }
  .grow { flex: 1; }
  .step { color: var(--t2); }
  .error { margin: 0; padding: 0 24px 8px; font-size: 13px; color: var(--bad); flex: none; }
  .body { flex: 1; min-height: 0; display: flex; }
  @container (max-width: 599px) {
    .wide { display: none; }
    .more { display: contents; }
    .bar { padding-left: 16px; }
    .body { flex-direction: column; }
    .body > :global(.list) { width: auto; max-height: 35%; flex: none; }
  }
  .empty { flex: 1; display: grid; place-items: center; font-size: 13px; color: var(--t3); }
</style>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Moon } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import { project } from '../lib/ipc'
  import { settings } from '../settings/store.svelte'
  import { queuedFor } from './inbox'
  import { night, removeNight, sendNightNow } from './night.svelte'
  import ChatHeader from './ChatHeader.svelte'
  import RawView from './RawView.svelte'
  import Thread from './Thread.svelte'
  import Todos from './Todos.svelte'
  import Composer from './Composer.svelte'
  import { chats, conv, git, gitKnownMissing, markCurrentSeen } from './state.svelte'
  import { projectFiles } from './ipc'
  import { atEnd } from './view'
  import { toast } from '../ui/toast.svelte'
  import { confirmState } from '../ui/confirm.svelte'
  import GitSetup from '../review/GitSetup.svelte'
  import AgentGate from './AgentGate.svelte'
  import ReviewView from '../review/ReviewView.svelte'
  import { closeReview, review } from '../review/review.svelte'

  let { bottom }: { bottom?: Snippet } = $props()

  let root: HTMLElement | undefined
  let scroller = $state<HTMLDivElement>()
  let content = $state<HTMLDivElement>()
  let files = $state<string[]>([])
  let stuck = true
  let raw = $state(false)

  const tonight = $derived(queuedFor(night.items, project ?? '', chats.current))
  const fail = (e: unknown) => toast(String(e))

  const shown = () => !!root && root.getClientRects().length > 0

  const follow = () => {
    if (stuck && scroller) scroller.scrollTop = scroller.scrollHeight
  }

  const onscroll = () => {
    if (scroller && !review.open) stuck = atEnd(scroller.scrollTop, scroller.clientHeight, scroller.scrollHeight)
  }

  $effect(() => {
    void projectFiles().then((f) => (files = f), (e) => toast(String(e)))
  })

  $effect(() => {
    void chats.current
    raw = false
    stuck = true
    follow()
  })

  $effect(() => {
    if (!content) return
    const observer = new ResizeObserver(follow)
    observer.observe(content)
    if (scroller) observer.observe(scroller)
    return () => observer.disconnect()
  })
</script>

<svelte:window
  onfocus={() => shown() && markCurrentSeen()}
  onkeydown={(e) => {
    if (e.key !== 'Escape' || !review.open || confirmState.open || !shown()) return
    const t = e.target as HTMLElement | null
    if (t?.closest('[role=menu], input, textarea, [contenteditable]')) return
    if (review.landing) return
    if (review.committing) review.committing = false
    else closeReview()
  }}
/>

<section class="chat" aria-label="Conversation" bind:this={root}>
  <ChatHeader {raw} ontoggleraw={() => (raw = !raw)} />
  {#if review.open}<ReviewView />{/if}
  <div class="scroll" hidden={review.open} bind:this={scroller} {onscroll}>
    <div bind:this={content}>
      {#if raw}<RawView onclose={() => (raw = false)} />{:else if !conv.loading}<Thread {files} />{/if}
      {#if !raw && tonight.length}
        <div class="tonight">
          {#each tonight as n (n.id)}
            <div class="queued">
              <Moon size={16} strokeWidth={1.5} />
              <span class="label">Queued for tonight at {settings.value.night.start}</span>
              <span class="text">{n.text}</span>
              <Button onclick={() => void sendNightNow(n.id).catch(fail)}>Send now</Button>
              <Button variant="ghost" onclick={() => void removeNight(n.id).catch(fail)}>Remove</Button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
  <div class="bottom" hidden={review.open}>
    <div class="stack">
      <AgentGate />
      {#if gitKnownMissing() && !git.dismissed}<GitSetup />{/if}
      <Todos todos={conv.value.todos} />
      {@render bottom?.()}
    </div>
    <Composer />
  </div>
</section>

<style>
  .chat { flex: 1; min-height: 0; overflow: hidden; display: flex; flex-direction: column; }
  .scroll { flex: 1 1 0; min-height: min(120px, 100%); overflow: auto; }
  .scroll[hidden], .bottom[hidden] { display: none; }
  .tonight { max-width: 720px; margin: 0 auto; padding: 0 24px 24px; display: flex; flex-direction: column; gap: 8px; }
  .queued { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--t2); }
  .queued > :global(svg) { flex: none; color: var(--acc-t); }
  .label { flex: none; }
  .text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t3); }
  .bottom { width: 100%; max-width: 720px; max-height: 60%; margin: 0 auto; padding: 0 24px 16px; flex: 0 1 auto; min-height: 0; display: flex; flex-direction: column; }
  .stack { flex: 0 3 auto; min-height: 0; overflow-y: auto; }
  .bottom > :global(.composer) { flex: 0 1 auto; min-height: 0; }
</style>

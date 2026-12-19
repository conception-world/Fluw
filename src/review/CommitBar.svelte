<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { Check, X } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Activity from '../chat/Activity.svelte'
  import { chats, currentMeta, send } from '../chat/state.svelte'
  import type { CheckResult } from '../chat/types'
  import { toast } from '../ui/toast.svelte'
  import { fixMessage } from './review'
  import { closeReview, commit, review } from './review.svelte'
  import * as ipc from './ipc'

  let { onclose }: { onclose: () => void } = $props()

  let message = $state(currentMeta()?.title ?? '')
  let phase = $state<'field' | 'running' | 'failed'>('field')
  let results = $state<CheckResult[]>([])
  let error = $state<string | null>(null)
  let input = $state<HTMLInputElement>()
  let alive = true

  onMount(() => input?.focus())
  onDestroy(() => {
    alive = false
    review.landing = false
  })

  $effect(() => {
    review.landing = phase === 'running'
  })

  const ready = $derived(message.trim() !== '')

  async function land() {
    phase = 'running'
    error = null
    try {
      const sha = await commit(message.trim())
      if (!alive) return
      toast(`Committed ${sha.slice(0, 7)}`)
      onclose()
    } catch (e) {
      if (!alive) return
      error = e instanceof Error ? e.message : String(e)
      phase = results.some((r) => !r.ok) ? 'failed' : 'field'
    }
  }

  async function confirm() {
    if (!ready || phase === 'running') return
    phase = 'running'
    error = null
    try {
      results = await ipc.reviewChecks()
    } catch (e) {
      if (!alive) return
      error = e instanceof Error ? e.message : String(e)
      phase = 'field'
      return
    }
    if (!alive) return
    if (review.changes?.files.some((f) => f.path === '.fluw/project.toml')) toast('Checks ran with the committed .fluw/project.toml. Your edits to it apply after this commit', 8000)
    if (results.every((r) => r.ok)) await land()
    else phase = 'failed'
  }

  async function sendToAgent() {
    if (!chats.current) return
    try {
      await send(fixMessage(results), [])
      closeReview()
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation()
      if (phase !== 'running') onclose()
    } else if (e.key === 'Enter' && phase === 'field' && (e.target as HTMLElement).tagName === 'INPUT') {
      e.preventDefault()
      void confirm()
    }
  }
</script>

<div class="commit" role="presentation" {onkeydown}>
  {#if phase === 'field'}
    <div class="row">
      <input bind:this={input} bind:value={message} aria-label="Commit message" placeholder="Commit message" spellcheck="false" />
      <Button variant="primary" disabled={!ready} onclick={() => void confirm()}>Commit</Button>
      <Button onclick={onclose}>Cancel</Button>
    </div>
  {:else if phase === 'running'}
    <Activity text="Running checks…" since={null} />
  {:else}
    <ul class="checks">
      {#each results as r (r.name)}
        <li>
          <span class="head" class:bad={!r.ok}>
            {#if r.ok}<Check size={16} strokeWidth={1.5} />{:else}<X size={16} strokeWidth={1.5} />{/if}
            <span>{r.name}</span>
          </span>
          {#if !r.ok}<pre>{r.output}</pre>{/if}
        </li>
      {/each}
    </ul>
    <div class="row">
      <Button variant="primary" onclick={() => void sendToAgent()}>Send to agent</Button>
      <Button onclick={() => void land()}>Commit anyway</Button>
      <Button onclick={onclose}>Cancel</Button>
    </div>
  {/if}
  {#if error}<pre class="error">{error}</pre>{/if}
</div>

<style>
  .commit { flex: none; display: flex; flex-direction: column; gap: 8px; padding: 8px 24px 12px; font-size: 13px; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  input { flex: 1 1 160px; min-width: 0; height: 32px; padding: 0 10px; border-radius: var(--r-ctl); background: var(--fill); color: var(--t1); font: inherit; outline: none; }
  input::placeholder { color: var(--t3); }
  .checks { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .head { display: flex; align-items: center; gap: 8px; color: var(--t1); }
  .head.bad { color: var(--bad); }
  pre { margin: 6px 0 0; padding: 8px 10px; max-height: 240px; overflow: auto; border-radius: var(--r-ctl); background: var(--fill); color: var(--t2); font: 12px/16px var(--font-code); white-space: pre-wrap; }
  .error { margin: 0; color: var(--bad); }
</style>

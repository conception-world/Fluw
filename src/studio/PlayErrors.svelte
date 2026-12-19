<script lang="ts">
  import { Check, CircleAlert, X } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { openFile } from '../editor/editors.svelte'
  import { fail } from '../git/fail'
  import type { PlayRun } from './playtest.svelte'
  import type { PlayError } from './playtest'

  let { run, onsend, onretry, ondismiss }: { run: PlayRun; onsend: () => void; onretry: () => void; ondismiss: () => void } = $props()

  const title = $derived(
    run.phase === 'failed'
      ? run.error
      : run.errors.length === 0
        ? 'No errors in the test'
        : `${run.errors.length} ${run.errors.length === 1 ? 'error' : 'errors'} in the test`,
  )

  const open = (e: PlayError) => {
    if (e.file) void openFile(e.file, e.line ?? undefined).catch(fail)
  }
</script>

<section class="card" aria-label="Test result">
  <div class="head" class:bad={run.phase === 'failed' || run.errors.length > 0}>
    {#if run.phase === 'tested' && run.errors.length === 0}<Check size={16} strokeWidth={1.5} />{:else}<CircleAlert size={16} strokeWidth={1.5} />{/if}
    <span class="title">{title}</span>
    <span class="grow"></span>
    {#if run.phase === 'failed'}<Button onclick={onretry}>Try again</Button>{/if}
    {#if run.phase === 'tested' && run.errors.length > 0}<Button variant="primary" onclick={onsend}>Send to agent</Button>{/if}
    <IconButton icon={X} label="Dismiss" onclick={ondismiss} />
  </div>
  {#if run.phase === 'tested' && run.errors.length > 0}
    <ul>
      {#each run.errors as e (e.raw)}
        <li>
          <span class="msg">{e.message}</span>
          {#if e.file}
            <button class="spot" onclick={() => open(e)}>{e.file}{e.line ? `:${e.line}` : ''}</button>
          {:else}
            <span class="none">not in the project</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .card { flex: none; margin: 0 24px 8px; padding: 6px 6px 6px 12px; border-radius: var(--r-card); background: var(--raised); font-size: 13px; }
  .head { display: flex; align-items: center; gap: 8px; min-height: 32px; color: var(--t1); }
  .head.bad { color: var(--bad); }
  .title { min-width: 0; overflow-wrap: anywhere; }
  .grow { flex: 1; }
  ul { list-style: none; margin: 0; padding: 0 6px 6px 0; display: flex; flex-direction: column; gap: 6px; max-height: 200px; overflow: auto; }
  li { display: flex; flex-direction: column; gap: 2px; }
  .msg { color: var(--t1); font: 12px/16px var(--font-code); overflow-wrap: anywhere; }
  .spot { align-self: flex-start; padding: 0; color: var(--acc-t); font: 12px/16px var(--font-code); }
  .spot:hover { text-decoration: underline; }
  .none { color: var(--t3); font-size: 12px; }
</style>

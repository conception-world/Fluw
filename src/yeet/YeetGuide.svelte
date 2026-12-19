<script lang="ts">
  import { onMount } from 'svelte'
  import { Check } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import { toast } from '../ui/toast.svelte'
  import CreateDialog from './CreateDialog.svelte'
  import { yeetHasProject, yeetPlugin, yeetPluginInstalled } from './ipc'
  import { installPlugin } from './plugin'
  import { startYeet, takeOver, yeet } from './yeet.svelte'
  import { GUIDE_LABELS, guideSteps, type GuideAction } from './guide'

  let { onclose }: { onclose: () => void } = $props()

  let dialog = $state<HTMLDialogElement>()
  let plugin = $state(false)
  let project = $state(false)
  let busy = $state(false)
  let creating = $state(false)
  let studio = $state(false)

  const steps = $derived(guideSteps({ plugin, project, phase: yeet.status.phase, connected: yeet.status.connected, studio }))
  const up = $derived(yeet.status.phase.kind === 'running' && yeet.status.connected)

  $effect(() => {
    if (!up) return void (studio = false)
    const look = () => void yeetPlugin().then((on) => (studio = on), () => (studio = false))
    look()
    const timer = setInterval(look, 2000)
    return () => clearInterval(timer)
  })

  async function refresh() {
    try {
      ;[plugin, project] = await Promise.all([yeetPluginInstalled(), yeetHasProject()])
    } catch (e) {
      toast(String(e))
    }
  }

  async function run(action: GuideAction) {
    if (action === 'create') return void (creating = true)
    busy = true
    try {
      if (action === 'plugin') await installPlugin()
      else if (action === 'start') await startYeet()
      else await takeOver()
      await refresh()
    } finally {
      busy = false
    }
  }

  onMount(() => {
    dialog?.showModal()
    void refresh()
  })
</script>

<svelte:window onfocus={() => void refresh()} />

<dialog bind:this={dialog} aria-labelledby="yeet-guide-title" oncancel={(e) => (e.preventDefault(), onclose())}>
  <h2 id="yeet-guide-title">Set up Yeet</h2>
  <p class="lead">Yeet keeps the scripts of your place in sync with files in this folder, so you and the agents can edit them as files. It's optional: agents can also work in Studio through the Studio MCP.</p>
  <ol>
    {#each steps as step, i (step.id)}
      <li class:done={step.done}>
        <span class="mark">{#if step.done}<Check size={14} strokeWidth={2} />{:else}{i + 1}{/if}</span>
        <div class="copy">
          <b>{step.title}</b>
          <span>{step.text}</span>
        </div>
        {#if step.action}
          <Button variant="secondary" disabled={busy || step.blocked} hint={step.blocked ? 'Create the project first' : undefined} onclick={() => void run(step.action!)}>{GUIDE_LABELS[step.action]}</Button>
        {/if}
      </li>
    {/each}
  </ol>
  <div class="buttons">
    <Button variant={steps.every((s) => s.done) ? 'primary' : 'ghost'} keys="Esc" onclick={onclose}>{steps.every((s) => s.done) ? 'Done' : 'Close'}</Button>
  </div>
</dialog>

{#if creating}
  <CreateDialog
    onclose={() => {
      creating = false
      void refresh()
    }}
  />
{/if}

<style>
  dialog { width: min(520px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  h2 { margin: 0 0 8px; font: 500 15px/20px var(--font-ui); }
  .lead { margin: 0 0 16px; font-size: 12px; line-height: 18px; color: var(--t2); }
  ol { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 4px; }
  li { display: grid; grid-template-columns: 20px minmax(0, 1fr) auto; align-items: center; gap: 12px; min-height: 48px; padding: 6px 8px; border-radius: var(--r-ctl); background: var(--surface); }
  .mark { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; font-size: 11px; background: var(--fill); color: var(--t2); }
  li.done .mark { background: var(--good); color: var(--bg); }
  .copy { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .copy b { font-weight: 500; }
  .copy span { font-size: 12px; line-height: 16px; color: var(--t3); }
  .buttons { display: flex; justify-content: flex-end; margin-top: 16px; }
</style>

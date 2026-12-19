<script lang="ts">
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import Chip from '../ui/Chip.svelte'
  import { project } from '../lib/ipc'
  import { git, publish } from './git.svelte'

  let { onclose }: { onclose: () => void } = $props()

  let dialog = $state<HTMLDialogElement>()
  let name = $state((project ?? '').replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '')
  let isPrivate = $state(true)

  onMount(() => {
    dialog?.showModal()
    dialog?.querySelector('input')?.select()
  })

  async function submit() {
    if (!name.trim() || git.busy) return
    onclose()
    await publish(name.trim(), isPrivate)
  }

  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.target instanceof HTMLButtonElement) return
    e.preventDefault()
    void submit()
  }
</script>

<dialog bind:this={dialog} aria-labelledby="publish-title" oncancel={(e) => (e.preventDefault(), onclose())} onkeydown={keydown}>
  <h2 id="publish-title">Publish to GitHub</h2>
  <label>
    <span>Repository name</span>
    <input bind:value={name} spellcheck="false" />
  </label>
  <div class="visibility" role="group" aria-label="Visibility">
    <Chip active={isPrivate} onclick={() => (isPrivate = true)}>Private</Chip>
    <Chip active={!isPrivate} onclick={() => (isPrivate = false)}>Public</Chip>
  </div>
  <div class="actions">
    <Button variant="ghost" keys="Esc" onclick={onclose}>Cancel</Button>
    <Button variant="primary" disabled={!name.trim() || git.busy} onclick={() => void submit()}>Publish</Button>
  </div>
</dialog>

<style>
  dialog { width: min(420px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  h2 { margin: 0 0 16px; font: 500 15px/20px var(--font-ui); }
  label { display: grid; gap: 4px; margin-bottom: 12px; }
  label span { font-size: 12px; line-height: 16px; color: var(--t3); }
  input { height: 32px; padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px var(--font-ui); outline: none; }
  input:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  .visibility { display: flex; gap: 4px; margin-bottom: 20px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>

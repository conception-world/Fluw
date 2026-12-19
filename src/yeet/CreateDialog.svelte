<script lang="ts">
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import { project } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import { createProject, createdText, yeet } from './yeet.svelte'

  let { onclose }: { onclose: () => void } = $props()

  let dialog = $state<HTMLDialogElement>()
  let name = $state((project ?? '').replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '')
  let conflicts = $state<string[] | null>(null)

  onMount(() => {
    dialog?.showModal()
    dialog?.querySelector('input')?.select()
  })

  async function submit(overwrite: boolean) {
    if (!name.trim() || yeet.busy) return
    const outcome = await createProject(name.trim(), overwrite)
    if (!outcome) return onclose()
    if (outcome.conflicts.length > 0 && !overwrite) {
      conflicts = outcome.conflicts
      return
    }
    toast(createdText(outcome))
    onclose()
  }

  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.target instanceof HTMLButtonElement || conflicts) return
    e.preventDefault()
    void submit(false)
  }
</script>

<dialog bind:this={dialog} aria-labelledby="create-title" oncancel={(e) => (e.preventDefault(), onclose())} onkeydown={keydown}>
  {#if conflicts}
    <h2 id="create-title">Replace existing files?</h2>
    <p>These files already exist. Replacing them keeps a backup of each one.</p>
    <ul>
      {#each conflicts as path (path)}
        <li>{path}</li>
      {/each}
    </ul>
    <div class="actions">
      <Button variant="ghost" keys="Esc" onclick={onclose}>Cancel</Button>
      <Button variant="primary" disabled={yeet.busy} onclick={() => void submit(true)}>Back up and replace</Button>
    </div>
  {:else}
    <h2 id="create-title">Create Yeet project</h2>
    <label>
      <span>Project name</span>
      <input bind:value={name} spellcheck="false" />
    </label>
    <div class="actions">
      <Button variant="ghost" keys="Esc" onclick={onclose}>Cancel</Button>
      <Button variant="primary" disabled={!name.trim() || yeet.busy} onclick={() => void submit(false)}>Create</Button>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(420px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  h2 { margin: 0 0 16px; font: 500 15px/20px var(--font-ui); }
  p { margin: 0 0 8px; color: var(--t2); }
  label { display: grid; gap: 4px; margin-bottom: 20px; }
  label span { font-size: 12px; line-height: 16px; color: var(--t3); }
  input { height: 32px; padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px var(--font-ui); outline: none; }
  input:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  ul { margin: 0 0 20px; padding: 8px 12px; max-height: 160px; overflow: auto; list-style: none; border-radius: var(--r-ctl); background: var(--well); font: 12px/20px var(--font-code); color: var(--t2); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>

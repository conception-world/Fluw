<script lang="ts">
  import Button from './Button.svelte'
  import { confirmState, settle } from './confirm.svelte'

  let dialog = $state<HTMLDialogElement>()

  $effect(() => {
    if (!confirmState.open) return dialog?.close()
    dialog?.showModal()
    dialog?.querySelector<HTMLButtonElement>('.actions button:last-child')?.focus()
  })

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.target instanceof HTMLButtonElement) return
    e.preventDefault()
    settle('ok')
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  oncancel={(e) => {
    e.preventDefault()
    settle('cancel')
  }}
  {onkeydown}
>
  {#if confirmState.open}
    <h2 id="confirm-title">{confirmState.open.title}</h2>
    <p class:info={confirmState.open.info}>{confirmState.open.text}</p>
    <div class="actions">
      {#if !confirmState.open.info}<Button variant="ghost" keys="Esc" onclick={() => settle('cancel')}>Cancel</Button>{/if}
      {#if confirmState.open.alt}<Button variant="ghost" onclick={() => settle('alt')}>{confirmState.open.alt}</Button>{/if}
      <Button variant="primary" keys="Enter" onclick={() => settle('ok')}>{confirmState.open.ok}</Button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(420px, 92vw);
    padding: 20px;
    border: 0;
    border-radius: var(--r-box);
    background: var(--raised);
    color: var(--t1);
    box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5);
  }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  h2 { margin: 0 0 8px; font: 500 15px/20px var(--font-ui); }
  p { margin: 0 0 20px; color: var(--t2); }
  p.info { max-height: 40vh; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; font: 12px/16px var(--font-code); user-select: text; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>

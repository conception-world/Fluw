<script lang="ts">
  import { dismiss, toasts } from './toast.svelte'
</script>

<div class="host" role="status" aria-live="polite">
  {#each toasts.list as t (t.id)}
    <p class="toast">
      {t.text}
      {#if t.action}
        {@const a = t.action}
        <button type="button" class="act" onclick={() => { dismiss(t.id); a.run() }}>{a.label}</button>
      {/if}
    </p>
  {/each}
</div>

<style>
  .host {
    position: fixed;
    left: 50%;
    bottom: 24px;
    z-index: 90;
    transform: translateX(-50%);
    width: max-content;
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 48px);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0;
    max-width: min(520px, calc(100vw - 32px));
    overflow-wrap: anywhere;
    padding: 8px 12px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    color: var(--t1);
    animation: toast-in 300ms var(--ease);
  }
  .toast:has(.act) { pointer-events: auto; }
  .act { flex: none; padding: 0; border: 0; background: none; color: var(--acc-t); font: inherit; cursor: pointer; }
  .act:hover { text-decoration: underline; }
  @keyframes toast-in { from { opacity: 0; transform: translateY(8px); } }
</style>

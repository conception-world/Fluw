<script lang="ts">
  import { CheckCircle2, ChevronDown, ChevronRight, Circle, CircleDot } from '@lucide/svelte'
  import type { Todo } from './types'

  let { todos }: { todos: Todo[] } = $props()

  let open = $state(true)
  const start = (node: HTMLElement) => {
    if ((node.closest('section')?.clientHeight ?? Infinity) < 420) open = false
  }
  const done = $derived(todos.filter((t) => t.status === 'completed').length)
</script>

{#if todos.length}
  <div class="todos" use:start>
    <button class="head" aria-expanded={open} onclick={() => (open = !open)}>
      {#if open}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}
      To-dos <span class="n">{done} of {todos.length}</span>
    </button>
    {#if open}
      <ul>
        {#each todos as t, i (i)}
          <li class={t.status}>
            {#if t.status === 'completed'}<CheckCircle2 size={14} strokeWidth={1.5} />
            {:else if t.status === 'in_progress'}<CircleDot size={14} strokeWidth={1.5} />
            {:else}<Circle size={14} strokeWidth={1.5} />{/if}
            <span>{t.status === 'in_progress' && t.activeForm ? t.activeForm : t.content}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .todos { padding-bottom: 8px; }
  .head { display: flex; align-items: center; gap: 8px; height: 28px; font-size: 12px; color: var(--t3); border-radius: 6px; }
  .head:hover { color: var(--t2); }
  .n { font-family: var(--font-code); font-variant-numeric: tabular-nums; }
  ul { margin: 0; padding: 0 0 0 22px; list-style: none; max-height: 120px; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 8px; min-height: 24px; font-size: 13px; color: var(--t2); }
  li :global(svg) { flex: none; color: var(--t3); }
  li.in_progress { color: var(--t1); }
  li.in_progress :global(svg) { color: var(--acc-t); }
  li.completed :global(svg) { color: var(--good); }
</style>

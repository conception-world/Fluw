<script lang="ts">
  import { X } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { agentTask, endTask, taskCopy, taskDone } from './task.svelte'

  let { where }: { where: string } = $props()

  const task = $derived(agentTask.current?.where === where ? agentTask.current : null)
  const copy = $derived(task ? taskCopy(task.kind, task.provider) : null)

  $effect(() => {
    const watched = task
    if (!watched) return
    const timer = setInterval(() => void taskDone(watched).then((done) => done && agentTask.current === watched && endTask()).catch(() => {}), 2000)
    return () => {
      clearInterval(timer)
      if (agentTask.current === watched) endTask()
    }
  })
</script>

{#if task && copy}
  <div class="task" role="group" aria-label={copy.title}>
    <div class="bar">
      <div class="copy">
        <span class="name">{copy.title}</span>
        <span class="text">{copy.text}</span>
      </div>
      <IconButton icon={X} label="Cancel" size={28} onclick={endTask} />
    </div>
    {#key task.tab.id}
      <div class="term">{#await import('../terminal/TerminalView.svelte') then { default: TerminalView }}<TerminalView tab={task.tab} visible />{/await}</div>
    {/key}
  </div>
{/if}

<style>
  .task { margin-top: 4px; display: flex; flex-direction: column; gap: 4px; }
  .bar { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 12px; padding: 4px 4px 4px 8px; }
  .copy { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .name { font-weight: 500; }
  .text { font-size: 12px; line-height: 16px; color: var(--t3); }
  .term { height: 240px; display: flex; flex-direction: column; border-radius: var(--r-ctl); overflow: hidden; }
</style>

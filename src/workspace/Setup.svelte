<script lang="ts">
  import { Check } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import { toast } from '../ui/toast.svelte'
  import { project } from '../lib/ipc'
  import { TOOLS, type Tool } from './types'
  import { TOOL_META, createSpace } from './space.svelte'

  let picked = $state<Tool[]>([])
  let busy = $state(false)

  const projectName = (project ?? '').split(/[\\/]/).filter(Boolean).pop() ?? 'Project'
  const chosen = $derived(TOOLS.filter((t) => picked.includes(t)))

  const toggle = (t: Tool) => (picked = picked.includes(t) ? picked.filter((p) => p !== t) : [...picked, t])

  async function create() {
    busy = true
    try {
      await createSpace(chosen)
    } catch (e) {
      toast(String(e))
    } finally {
      busy = false
    }
  }
</script>

<div class="empty">
  <div class="setup">
    <h1>Set up the workspace</h1>
    <p>Pick the tools for this project. Each one is its own folder and works without the others.</p>
    <div class="pick">
      {#each TOOLS as t (t)}
        {@const on = picked.includes(t)}
        <button class="opt" class:on aria-pressed={on} onclick={() => toggle(t)}>
          <span class="box" class:done={on}>{#if on}<Check size={10} strokeWidth={2.5} />{/if}</span>
          <b>{TOOL_META[t].label}</b>
          <span class="blurb">{TOOL_META[t].blurb}</span>
        </button>
      {/each}
    </div>
    <pre class="tree"><b>{projectName}/</b>
└─ <b>Workspace/</b>{#each chosen as t, i (t)}
   {i === chosen.length - 1 ? '└─' : '├─'} {`${TOOL_META[t].label}/`.padEnd(11)}<span>{TOOL_META[t].hint}</span>{/each}</pre>
    <div><Button variant="primary" disabled={!chosen.length || busy} hint="Pick at least one tool" onclick={() => void create()}>Create</Button></div>
  </div>
</div>

<style>
  .empty { flex: 1; min-width: 0; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); place-items: center; overflow-y: auto; padding: 24px; }
  .setup { width: min(460px, 100%); display: flex; flex-direction: column; gap: 16px; container-type: inline-size; }
  h1 { margin: 0; font: 600 18px/26px var(--font-ui); color: var(--t1); }
  p { margin: 0; color: var(--t2); }
  .pick { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  @container (max-width: 360px) {
    .pick { grid-template-columns: minmax(0, 1fr); }
  }
  .opt { min-width: 0; display: grid; grid-template-columns: 16px minmax(0, 1fr); column-gap: 10px; align-items: start; padding: 12px; border: 0; border-radius: 10px; background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); color: var(--t1); font: 13px/20px var(--font-ui); text-align: left; cursor: pointer; transition: box-shadow var(--fast) var(--ease); }
  .opt.on { box-shadow: inset 0 0 0 1.5px var(--acc); }
  .opt b { font-weight: 500; }
  .blurb { grid-column: 2; font-size: 12px; line-height: 16px; color: var(--t3); }
  .box { width: 14px; height: 14px; margin-top: 3px; border-radius: var(--r-key); box-shadow: inset 0 0 0 1.5px var(--t3); display: grid; place-items: center; color: var(--on-acc); }
  .box.done { background: var(--acc); box-shadow: none; }
  .tree { margin: 0; font: 12px/20px var(--font-code); color: var(--t3); background: var(--well); border-radius: var(--r-ctl); padding: 10px 12px; white-space: pre; overflow-x: auto; }
  .tree b { color: var(--t2); font-weight: 400; }
</style>

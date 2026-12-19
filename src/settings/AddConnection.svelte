<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import Button from '../ui/Button.svelte'
  import DiffLines from '../chat/DiffLines.svelte'
  import { project } from '../lib/ipc'
  import { mcpAdd, mcpPreview, type Cli, type McpChange, type McpServer } from './ipc'
  import { changeLines, CLI_NAMES, toEntry } from './mcp'

  let {
    name: startName = '',
    command: startCommand = '',
    installed,
    onclose,
    onsaved,
  }: { name?: string; command?: string; installed: Cli[]; onclose: () => void; onsaved: (list: McpServer[]) => void } = $props()

  let dialog = $state<HTMLDialogElement>()
  let name = $state(untrack(() => startName))
  let line = $state(untrack(() => startCommand))
  let env = $state('')
  let picked = $state<Cli[]>(untrack(() => [...installed]))
  let error = $state('')
  let changes = $state<McpChange[] | null>(null)
  let busy = $state(false)

  onMount(() => {
    dialog?.showModal()
    dialog?.querySelector('input')?.select()
  })

  function entry() {
    const result = toEntry(name, line, env, picked)
    if ('error' in result) error = result.error
    return 'entry' in result ? result.entry : null
  }

  async function run(work: () => Promise<void>) {
    busy = true
    error = ''
    try {
      await work()
    } catch (e) {
      error = String(e)
    }
    busy = false
  }

  const preview = () =>
    run(async () => {
      const e = entry()
      if (e) changes = await mcpPreview(e)
    })

  const save = () =>
    run(async () => {
      const e = entry()
      if (!e || !project) return
      onsaved(await mcpAdd(project, e))
      onclose()
    })

  function toggle(cli: Cli) {
    picked = picked.includes(cli) ? picked.filter((c) => c !== cli) : [...picked, cli]
  }
</script>

<dialog bind:this={dialog} aria-labelledby="add-connection-title" oncancel={(e) => (e.preventDefault(), onclose())} oninput={() => (changes = null)}>
  <h2 id="add-connection-title">Add connection</h2>
  <label>
    <span>Name</span>
    <input bind:value={name} spellcheck="false" />
  </label>
  <label>
    <span>Command or URL</span>
    <input class="mono" bind:value={line} spellcheck="false" placeholder="npx -y some-mcp" />
  </label>
  <label>
    <span>Environment</span>
    <textarea class="mono" bind:value={env} spellcheck="false" rows="3" placeholder="NAME=value"></textarea>
  </label>
  <div class="clis" role="group" aria-label="Add to">
    {#each ['claude', 'codex'] as const as cli (cli)}
      <label class="check">
        <input type="checkbox" checked={picked.includes(cli)} disabled={!installed.includes(cli)} onchange={() => toggle(cli)} />
        {CLI_NAMES[cli]}
      </label>
    {/each}
  </div>
  {#if changes}
    <div class="changes">
      {#each changes as change (change.file)}
        <div class="file">{change.file}</div>
        <DiffLines lines={changeLines(change.before, change.after)} />
      {/each}
    </div>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <Button variant="ghost" keys="Esc" onclick={onclose}>Cancel</Button>
    <Button disabled={busy} onclick={() => void preview()}>Preview</Button>
    <Button variant="primary" disabled={busy} onclick={() => void save()}>Save</Button>
  </div>
</dialog>

<style>
  dialog { width: min(560px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  h2 { margin: 0 0 16px; font: 500 15px/20px var(--font-ui); }
  label { display: grid; gap: 4px; margin-bottom: 12px; }
  label span { font-size: 12px; line-height: 16px; color: var(--t3); }
  input:not([type='checkbox']), textarea { padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px var(--font-ui); outline: none; border: 0; }
  input:not([type='checkbox']) { height: 32px; }
  textarea { padding: 6px 8px; resize: vertical; line-height: 20px; }
  .mono { font: 12.5px var(--font-code); }
  input:focus, textarea:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  .clis { display: flex; gap: 24px; margin-bottom: 16px; }
  .check { display: flex; align-items: center; gap: 8px; margin: 0; }
  .check input { accent-color: var(--acc); margin: 0; }
  .changes { max-height: 280px; overflow: auto; margin-bottom: 16px; border-radius: var(--r-key); background: var(--well); }
  .file { padding: 8px 12px 0; font: 12px var(--font-code); color: var(--t3); }
  .error { margin: 0 0 16px; color: var(--bad); font-size: 12px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>

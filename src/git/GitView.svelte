<script lang="ts">
  import { onMount } from 'svelte'
  import { Ellipsis, GitBranch, RefreshCw } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { toast } from '../ui/toast.svelte'
  import { createRepository } from '../chat/state.svelte'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'
  import BranchPicker from './BranchPicker.svelte'
  import ChangeList from './ChangeList.svelte'
  import History from './History.svelte'
  import PublishDialog from './PublishDialog.svelte'
  import { abort, canCommit, commit, commitLabel, counts, git, load, pull, push, resume, sections, sync } from './git.svelte'
  import { syncLabel } from './model'

  let field = $state<HTMLTextAreaElement>()
  let creating = $state(false)
  let branchButton = $state<HTMLButtonElement>()
  let more = $state<{ x: number; y: number; anchor: number } | null>(null)

  const status = $derived(git.status)
  const label = $derived(commitLabel(status))
  const ready = $derived(canCommit(status, git.message))
  const delta = (s: { ahead: number; behind: number }) => [s.ahead && `↑${s.ahead}`, s.behind && `↓${s.behind}`].filter(Boolean).join(' ')
  const published = $derived(!!status?.upstream)
  const conflicts = $derived(counts(status).conflicts)

  function grow() {
    if (!field) return
    field.style.height = 'auto'
    field.style.height = `${Math.min(field.scrollHeight, 120)}px`
  }

  $effect(() => {
    void git.message
    grow()
  })

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault()
      void commit()
    }
  }

  const moreItems = (): MenuItem[] => [
    { label: 'Pull', disabled: git.busy || !published, run: () => void pull() },
    { label: 'Push', disabled: git.busy, run: () => void push() },
    { separator: true },
    { label: 'Publish to GitHub', disabled: git.busy, run: () => (git.ui = 'publish') },
    { label: 'Refresh', run: () => void load() },
  ]

  function openMore(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    more = { x: box.right, y: box.bottom + 4, anchor: box.height + 8 }
  }

  async function create() {
    creating = true
    try {
      await createRepository()
      toast('Repository created')
      await load()
    } catch (e) {
      toast(String(e))
    } finally {
      creating = false
    }
  }

  onMount(() => void load())
</script>

<div class="head">
  <h2>Git</h2>
  <span class="grow"></span>
  {#if git.repo}
    <IconButton icon={RefreshCw} label={syncLabel(status?.upstream ?? null)} size={28} disabled={git.busy} onclick={() => void sync()} />
    <button class="more" aria-label="More actions" aria-haspopup="menu" onclick={openMore}><Ellipsis size={16} strokeWidth={1.5} /></button>
  {:else}
    <IconButton icon={RefreshCw} label="Refresh" size={28} disabled={git.busy} onclick={() => void load()} />
  {/if}
</div>
<div class="body">
{#if git.repo}
  <div class="branchbar">
    <button bind:this={branchButton} class="branch" aria-haspopup="dialog" onclick={() => (git.ui = 'branch')}>
      <GitBranch size={16} strokeWidth={1.5} />
      <span class="bname" title={status?.branch ?? 'No branch'}>{status?.branch ?? 'No branch'}</span>
    </button>
    {#if status && (status.ahead || status.behind)}
      <span class="delta">{delta(status)}</span>
    {/if}
  </div>
{/if}

{#if git.repo === false}
  <div class="setup">
    <p class="title">This project has no git repository</p>
    <p class="sub">Fluw uses it to save restore points before each message</p>
    <Button variant="primary" disabled={creating} onclick={() => void create()}>Create repository</Button>
  </div>
{:else if git.repo}
  {#if status?.operation}
    <div class="banner" role="status">
      <span>{status.operation === 'merge' ? 'Merge in progress' : 'Rebase in progress'}</span>
      <Button variant="secondary" disabled={git.busy || conflicts > 0} hint="Resolve the conflicts first" onclick={() => void resume()}>Continue</Button>
      <Button variant="ghost" disabled={git.busy} onclick={() => void abort()}>Abort</Button>
    </div>
  {/if}
  <div class="compose">
    <textarea bind:this={field} bind:value={git.message} rows="2" placeholder="Message" aria-label="Commit message" spellcheck="false" onkeydown={keydown}></textarea>
    <Button variant="primary" keys="Mod+Enter" disabled={git.busy || !ready} hint={conflicts ? 'Resolve the conflicts first' : 'Write a message first'} onclick={() => void commit()}>{label}</Button>
  </div>
  <div class="lists">
    {#each sections(status) as s (s.id)}
      <ChangeList title={s.title} section={s.id} files={s.files} />
    {:else}
      <p class="note">No changes</p>
    {/each}
    <History />
  </div>
{/if}
</div>

{#if git.ui === 'branch' && branchButton}
  <BranchPicker anchor={branchButton} onclose={() => (git.ui = null)} />
{/if}

{#if git.ui === 'publish'}
  <PublishDialog onclose={() => (git.ui = null)} />
{/if}

{#if more}
  <Menu items={moreItems()} x={more.x} y={more.y} anchor={more.anchor} align="end" label="Git actions" onclose={() => (more = null)} />
{/if}

<style>
  .head { flex: none; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 4px 0 8px; }
  h2 { margin: 0; font: 500 13px/20px var(--font-ui); }
  .more { width: 28px; height: 28px; display: grid; place-items: center; border-radius: var(--r-ctl); color: var(--t3); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .more:hover { background: var(--raised); color: var(--t1); }
  .branchbar { display: flex; align-items: center; gap: 8px; padding: 0 4px 6px; }
  .branch { min-width: 0; height: 28px; display: flex; align-items: center; gap: 6px; padding: 0 8px; border-radius: var(--r-ctl); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); color: var(--t1); font-size: 13px; }
  .branch:hover { background: var(--fill); }
  .bname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .delta { flex: none; font: 12px var(--font-code); color: var(--t3); }
  .grow { flex: 1; }
  .setup { display: grid; gap: 8px; justify-items: start; padding: 8px; }
  .title { margin: 0; font-size: 13px; line-height: 20px; color: var(--t1); }
  .sub { margin: -4px 0 0; font-size: 12px; line-height: 16px; color: var(--t3); }
  .banner { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; margin-bottom: 6px; padding: 4px 4px 4px 8px; border-radius: var(--r-ctl); background: var(--raised); }
  .banner span { flex: 1 0 100%; padding: 4px 0 0; font-size: 13px; color: var(--warn); }
  .compose { display: grid; gap: 6px; padding-bottom: 8px; }
  textarea { width: 100%; resize: none; padding: 6px 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px/20px var(--font-ui); outline: none; }
  textarea:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  .compose :global(.btn) { justify-content: center; }
  .body { flex: 1; min-height: 0; overflow-y: auto; }
  .note { margin: 0; padding: 8px; color: var(--t3); font-size: 13px; }
</style>

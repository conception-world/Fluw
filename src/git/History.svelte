<script lang="ts">
  import { untrack } from 'svelte'
  import { ChevronDown, ChevronRight } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { baseName } from '../editor/tabs'
  import { openDiff } from '../editor/editors.svelte'
  import { git, statusLetter } from './git.svelte'
  import { repoCommitFiles, repoLog, type GitFile, type LogEntry } from './ipc'
  import { firstPage, nextPage, PAGE_SIZE, relativeTime, type Pages } from './model'

  let open = $state(false)
  let pages = $state<Pages>({ items: [], more: false })
  let loading = $state(false)
  let expanded = $state<string | null>(null)
  let files = $state<Record<string, GitFile[]>>({})
  let menu = $state<{ x: number; y: number; commit: LogEntry } | null>(null)
  let fileMenu = $state<{ x: number; y: number; sha: string; file: GitFile } | null>(null)
  let token = 0

  const now = $derived.by(() => {
    void pages
    return Math.floor(Date.now() / 1000)
  })
  const fail = (e: unknown) => toast(String(e))
  const dirOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))
  const copy = (text: string) => void navigator.clipboard.writeText(text).catch(fail)

  async function reload() {
    const mine = ++token
    const limit = Math.max(PAGE_SIZE, pages.items.length)
    try {
      const got = await repoLog(0, limit)
      if (mine === token) pages = firstPage(got, limit)
    } catch (e) {
      if (mine === token) fail(e)
    }
  }

  async function more() {
    if (loading) return
    loading = true
    const mine = token
    try {
      const got = await repoLog(pages.items.length, PAGE_SIZE)
      if (mine === token) pages = nextPage(pages, got, PAGE_SIZE)
    } catch (e) {
      fail(e)
    } finally {
      loading = false
    }
  }

  $effect(() => {
    void git.rev
    if (open && git.repo) untrack(() => void reload())
  })

  async function toggle(c: LogEntry) {
    if (expanded === c.sha) {
      expanded = null
      return
    }
    expanded = c.sha
    if (files[c.sha]) return
    try {
      files[c.sha] = await repoCommitFiles(c.sha)
    } catch (e) {
      fail(e)
    }
  }

  const commitItems = (c: LogEntry): MenuItem[] => [
    { label: expanded === c.sha ? 'Hide files' : 'Show files', run: () => void toggle(c) },
    { separator: true },
    { label: 'Copy SHA', run: () => copy(c.sha) },
    { label: 'Copy message', run: () => copy(c.subject) },
  ]

  const fileItems = (sha: string, f: GitFile): MenuItem[] => [
    { label: 'Open changes', run: () => openDiff(sha, f.path) },
    { label: 'Copy path', run: () => copy(f.path) },
  ]

  function at(e: MouseEvent | KeyboardEvent) {
    e.preventDefault()
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const mouse = e instanceof MouseEvent && (e.clientX || e.clientY)
    return { x: mouse ? (e as MouseEvent).clientX : box.left + 16, y: mouse ? (e as MouseEvent).clientY : box.bottom }
  }

  const menuKey = (e: KeyboardEvent) => e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')
</script>

<section aria-label="History">
  <button class="toggle" aria-expanded={open} onclick={() => (open = !open)}>
    {#if open}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}
    <span class="title">History</span>
  </button>
  {#if open}
    <ul>
      {#each pages.items as c (c.sha)}
        <li>
          <button class="commit" aria-expanded={expanded === c.sha} onclick={() => void toggle(c)} oncontextmenu={(e) => (menu = { ...at(e), commit: c })} onkeydown={(e) => menuKey(e) && (menu = { ...at(e), commit: c })}>
            <span class="subject" title={c.subject}>{c.subject}</span>
            <span class="meta" title="{c.author} · {relativeTime(c.time, now)}">{c.author} · {relativeTime(c.time, now)}</span>
          </button>
          {#if expanded === c.sha}
            <ul class="files">
              {#each files[c.sha] ?? [] as f (f.path)}
                <li>
                  <button class="file" data-pick onclick={() => openDiff(c.sha, f.path)} oncontextmenu={(e) => (fileMenu = { ...at(e), sha: c.sha, file: f })} onkeydown={(e) => menuKey(e) && (fileMenu = { ...at(e), sha: c.sha, file: f })}>
                    <span class="name" title={baseName(f.path)}>{baseName(f.path)}</span>
                    <span class="dir" title={f.path}>{dirOf(f.path)}</span>
                    <span class="letter {f.status}">{statusLetter(f.status)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {:else}
        <li class="none">No commits yet</li>
      {/each}
    </ul>
    {#if pages.more}
      <div class="more"><Button variant="ghost" disabled={loading} onclick={() => void more()}>Load more</Button></div>
    {/if}
  {/if}
</section>

{#if menu}
  <Menu items={commitItems(menu.commit)} x={menu.x} y={menu.y} label="Commit actions" onclose={() => (menu = null)} />
{/if}

{#if fileMenu}
  <Menu items={fileItems(fileMenu.sha, fileMenu.file)} x={fileMenu.x} y={fileMenu.y} label="File actions" onclose={() => (fileMenu = null)} />
{/if}

<style>
  .toggle { width: 100%; height: 28px; display: flex; align-items: center; gap: 4px; padding: 0 4px; border-radius: var(--r-ctl); color: var(--t2); font-size: 12px; text-align: left; }
  .toggle:hover { color: var(--t1); }
  .title { font-weight: 500; }
  ul { list-style: none; margin: 0; padding: 0; }
  .commit { width: 100%; min-height: 40px; display: grid; gap: 0; align-content: center; padding: 4px 8px 4px 22px; border-radius: var(--r-ctl); text-align: left; transition: background-color var(--fast) var(--ease); }
  .commit:hover { background: var(--raised); }
  .subject { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; line-height: 20px; color: var(--t1); }
  .meta { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; line-height: 16px; color: var(--t3); }
  .file { width: 100%; height: 28px; display: flex; align-items: center; gap: 6px; padding: 0 8px 0 38px; border-radius: var(--r-ctl); color: var(--t1); font-size: 13px; text-align: left; transition: background-color var(--fast) var(--ease); }
  .file:hover { background: var(--raised); }
  .name { flex: none; max-width: 70%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dir { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t3); font-size: 12px; }
  .letter { flex: none; width: 12px; text-align: center; font: 500 11px var(--font-code); color: var(--t2); }
  .letter.modified, .letter.renamed { color: var(--warn); }
  .letter.added, .letter.untracked { color: var(--good); }
  .letter.deleted, .letter.conflicted { color: var(--bad); }
  .none { padding: 8px 8px 8px 22px; color: var(--t3); font-size: 13px; }
  .more { padding: 4px 0 8px 18px; }
</style>

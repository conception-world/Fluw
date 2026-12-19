<script lang="ts">
  import { ChevronDown, ChevronRight, File } from '@lucide/svelte'
  import { openFile } from '../editor/editors.svelte'
  import { toast } from '../ui/toast.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { MAX_RESULTS, parts, searchText, type Match, type SearchResult } from './search'

  let text = $state('')
  let include = $state('')
  let regex = $state(false)
  let caseSensitive = $state(false)
  let result = $state<SearchResult | null>(null)
  let error = $state('')
  let closed = $state<Record<string, boolean>>({})
  let timer: ReturnType<typeof setTimeout> | undefined
  let token = 0

  const total = $derived(result?.files.reduce((n, f) => n + f.matches.length, 0) ?? 0)

  async function run() {
    const mine = ++token
    error = ''
    if (!text) {
      result = null
      return
    }
    try {
      const found = await searchText({ text, regex, caseSensitive, include })
      if (mine === token) result = found
    } catch (e) {
      if (mine !== token) return
      result = null
      error = String(e)
    }
  }

  function schedule() {
    clearTimeout(timer)
    timer = setTimeout(run, 250)
  }

  function toggle(which: 'case' | 'regex') {
    if (which === 'case') caseSensitive = !caseSensitive
    else regex = !regex
    schedule()
  }

  const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)
  const dirOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))
  const go = (path: string, m: Match) => void openFile(path, m.line, undefined, { col: m.col, len: m.len }).catch((e) => toast(String(e)))
</script>

<div class="head"><h2>Search</h2></div>
<div class="query">
  <div class="field">
    <input bind:value={text} oninput={schedule} onkeydown={(e) => e.key === 'Enter' && (clearTimeout(timer), void run())} placeholder="Search" aria-label="Search" aria-invalid={!!error} spellcheck="false" />
    <Toggle label="Match case" pressed={caseSensitive} onclick={() => toggle('case')}>Aa</Toggle>
    <Toggle label="Use regular expression" pressed={regex} onclick={() => toggle('regex')}>.*</Toggle>
  </div>
  <div class="field">
    <input bind:value={include} oninput={schedule} placeholder="Files to include" aria-label="Files to include" spellcheck="false" />
  </div>
</div>
{#if error}
  <p class="note bad" role="alert">{error}</p>
{:else if result}
  <p class="note" role="status">{total} result{total === 1 ? '' : 's'} in {result.files.length} file{result.files.length === 1 ? '' : 's'}</p>
{/if}
<div class="results">
  {#each result?.files ?? [] as file (file.path)}
    <button class="file" aria-expanded={!closed[file.path]} onclick={() => (closed[file.path] = !closed[file.path])}>
      <span class="chev">{#if closed[file.path]}<ChevronRight size={14} strokeWidth={1.5} />{:else}<ChevronDown size={14} strokeWidth={1.5} />{/if}</span>
      <span class="icon"><File size={16} strokeWidth={1.5} /></span>
      <span class="name" title={file.path}>{nameOf(file.path)}</span>
      <span class="dir" title={file.path}>{dirOf(file.path)}</span>
      <span class="count">{file.matches.length}</span>
    </button>
    {#if !closed[file.path]}
      {#each file.matches as m (`${m.line}:${m.col}`)}
        {@const p = parts(m)}
        <button class="hit" data-pick onclick={() => go(file.path, m)}><span class="text">{p.before}<mark>{p.match}</mark>{p.after}</span></button>
      {/each}
    {/if}
  {/each}
  {#if result?.truncated}
    <p class="note">Showing the first {MAX_RESULTS} results</p>
  {/if}
</div>

<style>
  .head { flex: none; display: flex; align-items: center; height: 32px; padding: 0 8px; }
  h2 { margin: 0; font: 500 13px/20px var(--font-ui); }
  .query { display: grid; gap: 4px; padding: 0 0 6px; }
  .field { display: flex; align-items: center; height: 28px; border-radius: var(--r-key); background: var(--fill); }
  .field:focus-within { box-shadow: inset 0 0 0 1px var(--acc); }
  input { flex: 1; min-width: 0; border: 0; height: 100%; padding: 0 8px; background: transparent; color: var(--t1); font: 13px/20px var(--font-ui); outline: none; }
  input[aria-invalid='true'] { color: var(--bad); }
  .note { margin: 0; padding: 4px 8px 6px; color: var(--t3); font-size: 12px; }
  .note.bad { color: var(--bad); }
  .results { flex: 1; min-height: 0; overflow-y: auto; }
  .file { width: 100%; height: 28px; display: flex; align-items: center; gap: 6px; padding-right: 8px; border-radius: var(--r-ctl); color: var(--t1); font-size: 13px; text-align: left; white-space: nowrap; transition: background-color var(--fast) var(--ease); }
  .file:hover, .hit:hover { background: var(--raised); }
  .chev { width: 16px; flex: none; display: grid; place-items: center; color: var(--t3); }
  .icon { flex: none; display: grid; color: var(--t3); }
  .name { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .dir { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--t3); }
  .count { flex: none; font: 11px var(--font-code); color: var(--t3); }
  .hit { width: 100%; height: 24px; display: flex; align-items: center; padding: 0 8px 0 38px; border-radius: var(--r-ctl); color: var(--t2); text-align: left; }
  .text { overflow: hidden; text-overflow: ellipsis; white-space: pre; font: 12px var(--font-code); }
  mark { background: color-mix(in srgb, var(--acc) 35%, transparent); color: var(--t1); border-radius: 2px; }
</style>

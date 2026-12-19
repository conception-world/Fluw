<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { keyLabel } from '../lib/keys'
  import { keysOf, list as listCommands, register } from '../lib/commands.svelte'
  import { fsListFiles, onFsChanged } from '../files/fs'
  import { openFile } from '../editor/editors.svelte'
  import { toast } from '../ui/toast.svelte'
  import { filterBy, filterFiles, matchNames, parseQuery, parts } from './fuzzy'
  import { Folder, Plus } from '@lucide/svelte'
  import type { IconComponent } from '../ui/types'
  import { spaceList, spaceMove, spaceNew } from '../workspace/ipc'
  import { TOOL_META, searchVault, space } from '../workspace/space.svelte'
  import { toggleNoteSide } from '../workspace/note/NoteSide.svelte'
  import { folderLabel, moveTargets, relocateItem } from '../workspace/relocate'
  import { editors } from '../editor/editors.svelte'
  import { activePath } from '../editor/groups'
  import { projectPath, tabKind } from '../editor/tabs'
  import { project } from '../lib/ipc'
  import { showSide } from '../frame/layout.svelte'

  type Row = { key: string; name: string; hit: number[]; folder?: string; keys?: string; icon?: IconComponent; run: () => void }
  type NoteFile = { path: string; name: string; folder: string; icon: IconComponent }

  let shown = $state(false)
  let value = $state('')
  let index = $state(0)
  let files = $state<string[]>([])
  let notes = $state<NoteFile[]>([])
  let mode = $state<'files' | 'notes' | 'move'>('files')
  let folders = $state<string[]>([])
  let moving = ''
  let input = $state<HTMLInputElement>()
  let ul = $state<HTMLUListElement>()
  let restore: HTMLElement | null = null
  let cache: Promise<string[]> | null = null

  const commandMode = $derived(value.startsWith('>'))

  const rows = $derived.by((): Row[] => {
    if (commandMode) {
      return filterBy(value.slice(1).trim(), listCommands(), (c) => c.label, 100).map(({ item, indices }) => ({
        key: item.id,
        name: item.label,
        hit: indices,
        keys: keysOf(item) ?? undefined,
        run: item.run,
      }))
    }
    if (mode === 'notes') return noteRows(value.trim())
    if (mode === 'move')
      return filterBy(value.trim(), folders, folderLabel, 100).map(({ item, indices }) => ({
        key: item,
        name: folderLabel(item),
        hit: indices,
        icon: Folder,
        run: () => void relocateItem('vault', moving, () => spaceMove(moving, item)),
      }))
    const { text, line } = parseQuery(value)
    return filterFiles(text, files, 50).map((h) => {
      const at = h.path.lastIndexOf('/') + 1
      return {
        key: h.path,
        name: h.path.slice(at),
        hit: h.indices.filter((i) => i >= at).map((i) => i - at),
        folder: h.path.slice(0, Math.max(at - 1, 0)),
        run: () => void openFile(h.path, line ?? undefined).catch((e) => toast(String(e))),
      }
    })
  })

  const fail = (e: unknown) => toast(String(e))

  function noteRows(text: string): Row[] {
    const { hits, create } = matchNames(text, notes)
    const rows: Row[] = hits.map(({ item, indices }) => ({
      key: item.path,
      name: item.name,
      hit: indices,
      folder: item.folder,
      icon: item.icon,
      run: () => void openFile(`Workspace/${item.path}`).catch(fail),
    }))
    if (create) rows.push({ key: ':create', name: `Create "${text}"`, hit: [], icon: Plus, run: () => void createNote(text) })
    return rows
  }

  async function createNote(name: string) {
    try {
      await openFile(`Workspace/${await spaceNew('vault', name, false)}`)
    } catch (e) {
      fail(e)
    }
  }

  async function loadNotes() {
    const lists = await Promise.all([spaceList('vault'), spaceList('notes')])
    notes = lists.flat().filter((i) => !i.dir && /\.md$/i.test(i.name)).map((i) => ({
      path: i.path,
      name: i.name.slice(0, -3),
      folder: i.path.split('/').slice(0, -1).join(' / '),
      icon: TOOL_META[i.tool].icon,
    }))
  }

  const activeVaultFile = () => {
    const key = activePath(editors)
    return (key && /^Workspace\/(Vault\/.+)$/.exec(projectPath(key, project ?? ''))?.[1]) || null
  }

  async function loadFolders(path: string) {
    const items = await spaceList('vault')
    folders = moveTargets(path, items.filter((i) => i.dir).map((i) => i.path))
  }

  function renameNote() {
    const path = activeVaultFile()
    if (!path) return
    space.renameAsk = path
    showSide('work')
  }

  async function show(prefix: string, next: 'files' | 'notes' | 'move' = 'files') {
    restore ??= document.activeElement as HTMLElement | null
    mode = next
    value = prefix
    index = 0
    shown = true
    if (next === 'notes') void loadNotes().catch(fail)
    else if (next === 'move') {
      moving = activeVaultFile() ?? ''
      folders = []
      void loadFolders(moving).catch(fail)
    } else {
      cache ??= fsListFiles()
      cache.then((f) => (files = f)).catch((e) => ((cache = null), fail(e)))
    }
    await tick()
    input?.focus()
  }

  function hide() {
    shown = false
    restore?.focus()
    restore = null
  }

  function accept(row: Row | undefined) {
    if (!row) return
    hide()
    row.run()
  }

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key === 'Escape') hide()
    else if (e.key === 'ArrowDown') index = Math.min(index + 1, rows.length - 1)
    else if (e.key === 'ArrowUp') index = Math.max(index - 1, 0)
    else if (e.key === 'Enter') accept(rows[index])
    else if ((e.ctrlKey || e.metaKey) && /^[pP]$/.test(e.key)) {
      const wantCommands = e.shiftKey
      if (wantCommands !== commandMode || mode !== 'files') void show(wantCommands ? '>' : '')
    } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && /^[oO]$/.test(e.key)) void show('', 'notes')
    else return
    e.preventDefault()
  }

  $effect(() => {
    void value
    index = 0
  })

  $effect(() => {
    void index
    ul?.querySelector('.active')?.scrollIntoView({ block: 'nearest' })
  })

  onMount(() => {
    const watching = onFsChanged(() => (cache = null))
    const disposers = [
      register({ id: 'palette.files', label: 'Go to file', keys: 'Mod+P', run: () => void show('') }),
      register({ id: 'palette.commands', label: 'Show all commands', keys: 'Mod+Shift+P', run: () => void show('>') }),
      register({ id: 'palette.notes', label: 'Go to note', keys: 'Mod+Shift+O', run: () => void show('', 'notes') }),
      register({ id: 'workspace.renameNote', label: 'Rename note', when: () => !!activeVaultFile(), run: renameNote }),
      register({ id: 'workspace.moveNote', label: 'Move note to…', when: () => !!activeVaultFile(), run: () => void show('', 'move') }),
      register({ id: 'workspace.notePanel', label: 'Toggle note panel', when: () => tabKind(activePath(editors) ?? '') === 'note', run: toggleNoteSide }),
      register({ id: 'workspace.searchVault', label: 'Search workspace', when: () => !!space.info?.tools.vault, run: () => searchVault() }),
    ]
    return () => {
      disposers.forEach((d) => d())
      void watching.then((unlisten) => unlisten())
    }
  })
</script>

{#if shown}
  <div class="scrim" role="presentation" onpointerdown={hide}></div>
  {@const notesMode = mode !== 'files' && !commandMode}
  {@const title = mode === 'move' ? 'Move note to' : 'Go to note'}
  <div class="palette" role="dialog" aria-label={commandMode ? 'Commands' : notesMode ? title : 'Go to file'}>
    {#if notesMode}<span class="mode">{title}</span>{/if}
    <input
      bind:this={input}
      bind:value
      {onkeydown}
      placeholder={commandMode ? 'Type a command' : mode === 'move' ? 'Type a folder name' : notesMode ? 'Type a note name' : 'Go to file, or type > for commands'}
      aria-label="Search"
      aria-controls="palette-list"
      spellcheck="false"
      autocomplete="off"
    />
    <ul id="palette-list" role="listbox" bind:this={ul}>
      {#each rows as row, i (row.key)}
        <li role="option" aria-selected={i === index} class:active={i === index}>
          <button type="button" tabindex="-1" class:note={notesMode} onpointermove={() => (index = i)} onpointerdown={(e) => e.preventDefault()} onclick={() => accept(row)}>
          {#if row.icon}<row.icon size={14} strokeWidth={1.5} />{/if}
          <span class="name">{#each parts(row.name, row.hit) as p}<span class:hit={p.on}>{p.text}</span>{/each}</span>
          {#if row.folder}<span class="folder">{row.folder}</span>{/if}
          {#if row.keys}<kbd>{keyLabel(row.keys)}</kbd>{/if}
          </button>
        </li>
      {:else}
        <li class="none">{commandMode ? 'No matching commands' : mode === 'move' ? 'No other folders' : notesMode ? 'No notes yet' : 'No matching files'}</li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; }
  .palette {
    position: fixed;
    z-index: 41;
    top: 48px;
    left: 50%;
    width: min(560px, calc(100vw - 32px));
    transform: translateX(-50%);
    padding: 4px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    animation: palette-in var(--menu) var(--ease);
  }
  @keyframes palette-in { from { opacity: 0; transform: translateX(-50%) translateY(-4px); } }
  input {
    width: 100%;
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-ctl);
    background: var(--well);
    color: var(--t1);
    font: 14px/20px var(--font-ui);
    outline: none;
  }
  input:focus-visible { outline: 2px solid var(--acc-t); outline-offset: -2px; }
  ul { list-style: none; margin: 4px 0 0; padding: 0; max-height: 320px; overflow-y: auto; }
  li { border-radius: var(--r-ctl); }
  li.active { background: var(--fill); }
  button {
    width: 100%;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    border-radius: var(--r-ctl);
    text-align: left;
    font: 14px/20px var(--font-ui);
  }
  .name { color: var(--t3); white-space: nowrap; }
  .name .hit { color: var(--t1); font-weight: 600; }
  .folder { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t3); font-size: 12px; direction: rtl; text-align: left; }
  kbd { margin-left: auto; }
  .mode { position: absolute; top: 4px; right: 16px; height: 36px; display: flex; align-items: center; font: 11px var(--font-code); color: var(--t3); pointer-events: none; }
  button.note { gap: 8px; }
  button.note > :global(svg) { flex: none; color: var(--t3); }
  button.note .folder { flex: none; margin-left: auto; padding-left: 16px; font-size: 11px; direction: ltr; }
  .none { height: 32px; display: flex; align-items: center; padding: 0 12px; color: var(--t3); }
</style>

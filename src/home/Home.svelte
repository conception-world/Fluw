<script lang="ts">
  import { onMount } from 'svelte'
  import { FolderOpen, GitFork } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Button from '../ui/Button.svelte'
  import WindowControls from '../ui/WindowControls.svelte'
  import Setup from './Setup.svelte'
  import { toast } from '../ui/toast.svelte'
  import { fail } from '../git/fail'
  import { repoClone } from '../git/ipc'
  import { inTauri, pickFolder, projectOpen, recentList, type Recent } from '../lib/ipc'
  import { keyLabel } from '../lib/keys'
  import { keysOf, listenCommands, register, setShortcuts } from '../lib/commands.svelte'
  import { RECENT_KEYS } from './keys'
  import { onSettingsChanged, settingsGet, type Settings as Prefs } from '../settings/ipc'
  import { applyZoom } from '../settings/store.svelte'

  let recent = $state<Recent[]>([])
  let cloning = $state(false)
  let dialog = $state<HTMLDialogElement>()
  let url = $state('')
  let parent = $state('')
  let busy = $state(false)
  const canClone = $derived(!!url.trim() && !!parent && !busy)

  async function go(pick: () => string | null | Promise<string | null>) {
    try {
      const path = await pick()
      if (!path) return
      await projectOpen(path)
      if (inTauri) await getCurrentWindow().close()
    } catch (e) {
      toast(String(e))
    }
  }

  const browse = () => go(pickFolder)

  function openClone() {
    cloning = true
    queueMicrotask(() => {
      dialog?.showModal()
      dialog?.querySelector('input')?.focus()
    })
  }

  function closeClone() {
    if (busy) return
    dialog?.close()
    cloning = false
  }

  async function chooseParent() {
    try {
      parent = (await pickFolder()) ?? parent
    } catch (e) {
      toast(String(e))
    }
  }

  async function clone() {
    if (!canClone) return
    busy = true
    try {
      const folder = await repoClone(url.trim(), parent)
      busy = false
      await go(() => folder)
    } catch (e) {
      fail(e)
    } finally {
      busy = false
    }
  }

  onMount(() => {
    const apply = (s: Prefs) => {
      setShortcuts(s.shortcuts)
      void applyZoom(s.appearance.zoom)
    }
    void settingsGet().then(apply).catch(() => {})
    const zoomOff = onSettingsChanged(apply)
    recentList()
      .then((list) => (recent = list))
      .catch((e) => toast(String(e)))
    const disposers = [
      register({ id: 'project.open', label: 'Open folder', keys: 'Mod+O', run: () => void browse() }),
      ...RECENT_KEYS.map((c, i) => register({ ...c, run: () => void go(() => recent[i]?.path ?? null) })),
    ]
    const stopKeys = listenCommands()
    return () => {
      stopKeys()
      disposers.forEach((d) => d())
      void zoomOff.then((off) => off())
    }
  })
</script>

<div class="home">
  <header class="bar" data-tauri-drag-region><WindowControls /></header>
  <div class="scroll">
    <main>
      <h1>Fluw</h1>
      <div class="actions">
        <Button variant="primary" icon={FolderOpen} keys="Mod+O" onclick={browse}>Open folder</Button>
        <Button variant="secondary" icon={GitFork} onclick={openClone}>Clone repository</Button>
      </div>
      <Setup />
      <section aria-labelledby="recent-title">
        <h2 id="recent-title">Recent</h2>
        {#if recent.length}
          <ul>
            {#each recent as p, i (p.path)}
              <li>
                <button class="row" title={p.path} onclick={() => go(() => p.path)}>
                  <span class="name">{p.name}</span>
                  <span class="path mono">{p.path}</span>
                  {#if i < 9 && keysOf(RECENT_KEYS[i])}<kbd>{keyLabel(keysOf(RECENT_KEYS[i])!)}</kbd>{/if}
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="none">No recent projects</p>
        {/if}
      </section>
    </main>
  </div>
</div>

{#if cloning}
  <dialog bind:this={dialog} aria-labelledby="clone-title" oncancel={(e) => (e.preventDefault(), closeClone())} onkeydown={(e) => e.key === 'Enter' && !(e.target instanceof HTMLButtonElement) && (e.preventDefault(), void clone())}>
    <h2 id="clone-title">Clone repository</h2>
    <label>
      <span>Repository URL</span>
      <input bind:value={url} placeholder="https://github.com/user/repo.git" spellcheck="false" disabled={busy} />
    </label>
    <div class="field">
      <span>Folder</span>
      <div class="pick">
        <span class="chosen mono" class:empty={!parent}>{parent || 'Choose where to clone'}</span>
        <Button variant="secondary" disabled={busy} onclick={() => void chooseParent()}>Choose folder</Button>
      </div>
    </div>
    <div class="buttons">
      <Button variant="ghost" keys="Esc" disabled={busy} onclick={closeClone}>Cancel</Button>
      <Button variant="primary" disabled={!canClone} hint={busy ? 'Cloning' : 'Enter a URL and choose a folder'} onclick={() => void clone()}>{busy ? 'Cloning…' : 'Clone'}</Button>
    </div>
  </dialog>
{/if}

<style>
  .home { height: 100vh; display: grid; grid-template-rows: 40px minmax(0, 1fr); overflow: hidden; }
  .bar { display: flex; }
  .scroll { min-height: 0; overflow-y: auto; }
  main { width: min(560px, calc(100% - 48px)); margin: clamp(16px, 6vh, 48px) auto 0; padding-bottom: 24px; display: flex; flex-direction: column; align-items: flex-start; gap: 24px; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  dialog { width: min(480px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  dialog h2 { margin: 0 0 16px; padding: 0; font: 500 15px/20px var(--font-ui); color: var(--t1); }
  label, .field { display: grid; gap: 4px; margin-bottom: 12px; }
  label > span, .field > span { font-size: 12px; line-height: 16px; color: var(--t3); }
  input { height: 32px; padding: 0 8px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px var(--font-ui); outline: none; }
  input:focus { box-shadow: inset 0 0 0 1px var(--acc); }
  .pick { display: flex; align-items: center; gap: 8px; }
  .chosen { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  .chosen.empty { color: var(--t3); font-family: var(--font-ui); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
  h1 { margin: 0; font: 500 28px/36px var(--font-ui); }
  section { width: 100%; padding: 8px; border-radius: var(--r-card); background: var(--surface); }
  h2 { margin: 0; padding: 4px 8px 8px; font: 12px/16px var(--font-ui); color: var(--t3); }
  ul { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 4px; }
  .row {
    width: 100%;
    height: 36px;
    display: grid;
    grid-template-columns: minmax(0, auto) minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    text-align: left;
    transition: background-color var(--fast) var(--ease);
  }
  .row:hover { background: var(--raised); }
  .name { min-width: 0; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .path { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--t3); }
  .none { margin: 0; padding: 8px; color: var(--t3); }
</style>

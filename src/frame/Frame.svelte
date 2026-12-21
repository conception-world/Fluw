<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import TitleBar from './TitleBar.svelte'
  import Rail from './Rail.svelte'
  import NightView from '../chat/NightView.svelte'
  import ChatList from '../chat/ChatList.svelte'
  import FileTree from '../files/FileTree.svelte'
  import SearchView from '../search/SearchView.svelte'
  import GitView from '../git/GitView.svelte'
  import WorkspaceView from '../workspace/WorkspaceView.svelte'
  import Setup from '../workspace/Setup.svelte'
  import Welcome from '../chat/Welcome.svelte'
  import AgentGate from '../chat/AgentGate.svelte'
  import { loadSpace, needsSetup } from '../workspace/space.svelte'
  import { startGit } from '../git/git.svelte'
  import ChatView from '../chat/ChatView.svelte'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Strip from './Strip.svelte'
  import { MessageSquare, Minus, PanelLeftOpen, X } from '@lucide/svelte'
  import { checkLongChat, chats, currentMeta, initChats, newChat } from '../chat/state.svelte'
  import { onToolsOpen } from '../chat/ipc'
  import Resizer from './Resizer.svelte'
  import { VIEWS } from './views'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { frame, flushLayout, setFocus, setLayout } from './layout.svelte'
  import { CHAT_MIN, DEFAULT_LAYOUT, EDITOR_MIN, GAP, PANEL_MIN, SIDE_MIN, clampShare, closePane, effectiveLayout, minimizePane, minimizePanel, pickSide, revealPane, tabOpened, showPanel, togglePane, togglePanel, type PaneKey, type View } from '../lib/layout'
  import { inTauri, openFolder } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import { access, checkWritable } from '../lib/access.svelte'
  import TerminalPanel from '../terminal/TerminalPanel.svelte'
  import { addTerminal, terms } from '../terminal/terminals.svelte'
  import Palette from '../palette/Palette.svelte'
  import EditorArea from '../editor/EditorArea.svelte'
  import { closeAllEditors, closeOthers, confirmWindowClose, editorLayout, editors, openFile, openPreview, requestClose, restoreEditors, saveActive, saveAll, saveAs, canSaveAs, splitActive, startDiskWatch } from '../editor/editors.svelte'
  import { activePath, pathsOf } from '../editor/groups'
  import { isMarkdown, tabKind, tabLabel } from '../editor/tabs'
  import { noteReveal } from '../workspace/note/reveal.svelte'
  import { listenCommands, register } from '../lib/commands.svelte'
  import { blockReload } from '../lib/shortcuts'
  import { watchStudio } from '../studio/studio.svelte'
  import Settings from '../settings/Settings.svelte'
  import { watchRulesConflict } from '../settings/rules.svelte'
  import { watchNight } from '../chat/night.svelte'
  import { closeSettings, settings, toggleSettings, watchSettings } from '../settings/store.svelte'
  import { watchAccounts } from '../accounts/accounts.svelte'
  import { watchYeet } from '../yeet/yeet.svelte'
  import { watchOutput } from '../studio/output.svelte'
  import { watchPlaytest } from '../studio/playtest.svelte'
  import { loadMonaco, onMonaco } from '../editor/lazy'

  const isPreviewable = (path: string | null) => !!path && tabKind(path) === 'text' && isMarkdown(path)
  let width = $state(window.innerWidth)
  let height = $state(window.innerHeight)
  const layout = $derived(frame.layout)
  const view = $derived(VIEWS.find((v) => v.id === layout.view) ?? VIEWS[0])

  const editorHas = $derived(editors.groups.length > 0)
  const chatOpen = $derived(layout.chat === 'open')
  const shownLayout = $derived({ ...layout, editorPane: editorHas ? layout.editorPane : 'closed' })
  const plain = $derived(effectiveLayout(shownLayout, { width, height }, frame.focus))
  const setup = $derived((layout.side || plain.side.mode === 'overlay') && view.id === 'work' && needsSetup())
  const eff = $derived(setup ? effectiveLayout({ ...shownLayout, chat: 'open' }, { width, height }, 'chat') : plain)
  const narrow = $derived(eff.side.mode === 'overlay')
  const sideShown = $derived(narrow ? frame.overlay : eff.side.mode === 'docked')
  const editorOpen = $derived(eff.editor.mode === 'docked')
  const mainShown = $derived(eff.chat.mode === 'docked')
  const activeTab = $derived(activePath(editors))
  const chatTitle = $derived(currentMeta()?.title ?? 'Chat')
  const tabsKey = $derived(editors.groups.map((g) => `${g.active}|${g.tabs.join('\n')}`).join('\u0000'))

  let ready = false
  let seenTabs = ''
  let seenPaths = new Set<string>()
  let seenActive: string | null = null
  let chatsReady = false
  let seenChat: string | null = null
  let seenReveal = editors.reveal?.nonce ?? 0
  let seenNote = noteReveal.nonce
  let sideEl = $state<HTMLElement>()

  function rememberTabs() {
    seenTabs = tabsKey
    seenPaths = new Set(pathsOf(editors))
    seenActive = activePath(editors)
  }

  let closeTimer = 0
  let pickAt = -Infinity
  let renameAt = -Infinity

  function closeOverlay() {
    clearTimeout(closeTimer)
    if (renameAt > pickAt) return
    if (performance.now() - pickAt > PICK_WINDOW) frame.overlay = false
    else closeTimer = window.setTimeout(() => (frame.overlay = false), PICK_CLOSE_DELAY)
  }

  function sideDown(e: MouseEvent) {
    if (e.detail > 1) clearTimeout(closeTimer)
    else pickAt = performance.now()
  }

  function showEditor() {
    setFocus('editor')
    closeOverlay()
    if (frame.layout.editorPane !== 'open') setLayout(revealPane(frame.layout, 'editorPane'), { now: true })
  }

  function showChat() {
    setFocus('chat')
    if (frame.layout.chat !== 'open') setLayout(revealPane(frame.layout, 'chat'), { now: true })
  }

  function toggleRegion(key: PaneKey) {
    const focus = key === 'chat' ? 'chat' : 'editor'
    const region = key === 'chat' ? eff.chat : eff.editor
    if (frame.layout[key] === 'open' && region.mode === 'strip') return setFocus(focus)
    const next = togglePane(frame.layout, key)
    setLayout(next, { now: true })
    if (next[key] === 'open') setFocus(focus)
  }

  function closeSide() {
    if (narrow) frame.overlay = false
    else setLayout({ ...frame.layout, side: false }, { now: true })
  }

  function pick(id: View) {
    clearTimeout(closeTimer)
    closeSettings()
    const next = pickSide(frame.layout, id, narrow, frame.overlay)
    frame.overlay = next.overlay
    if (next.layout !== frame.layout) setLayout(next.layout, { now: true })
  }

  function settingsClick() {
    frame.overlay = false
    toggleSettings()
  }

  const POPUP = '[role=menu], [role=dialog], [role=listbox], [role=tooltip]'
  const PICK_WINDOW = 500
  const PICK_CLOSE_DELAY = PICK_WINDOW
  const overlayOpen = () => narrow && frame.overlay
  const element = (t: EventTarget | null) => (t instanceof Element ? t : null)

  function windowKey(e: KeyboardEvent) {
    renameAt = -Infinity
    const t = element(e.target)
    if (e.key !== 'Escape' || !overlayOpen() || t?.closest(POPUP) || (t && sideEl?.contains(t))) return
    e.stopPropagation()
    frame.overlay = false
  }

  function sideDouble() {
    clearTimeout(closeTimer)
    renameAt = performance.now()
  }

  function sideKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !overlayOpen() || e.defaultPrevented || element(e.target)?.closest(POPUP)) return
    e.stopPropagation()
    frame.overlay = false
  }

  function sideClick(e: MouseEvent) {
    if (e.detail === 1 && overlayOpen() && element(e.target)?.closest('button, [role=button], [role=treeitem]')?.hasAttribute('data-pick')) closeOverlay()
  }

  function outside(e: PointerEvent) {
    const t = element(e.target)
    if (!sideEl?.contains(t)) renameAt = -Infinity
    if (!overlayOpen() || !t || sideEl?.contains(t) || t.closest(`nav.rail button, ${POPUP}`)) return
    frame.overlay = false
  }

  $effect.pre(() => {
    void narrow
    untrack(() => (frame.overlay = false))
  })

  $effect.pre(() => {
    const key = tabsKey
    if (!ready || key === seenTabs) return
    const opened = tabOpened({ paths: seenPaths, active: seenActive }, pathsOf(editors), activePath(editors))
    rememberTabs()
    if (opened) untrack(showEditor)
  })

  $effect.pre(() => {
    const a = editors.reveal?.nonce ?? 0
    const b = noteReveal.nonce
    if (a === seenReveal && b === seenNote) return
    seenReveal = a
    seenNote = b
    untrack(showEditor)
  })

  $effect.pre(() => {
    const id = chats.current
    if (!chatsReady || id === seenChat) return
    seenChat = id
    if (id) untrack(() => {
      setFocus('chat')
      closeOverlay()
    })
  })

  $effect.pre(() => {
    frame.effective = eff
  })

  $effect(() => {
    void settings.loaded
    void settings.value.warnTokens
    checkLongChat()
  })

  $effect(() => {
    const editor = editorLayout()
    if (!ready) return
    if (JSON.stringify(editor) !== JSON.stringify(frame.layout.editor ?? null) && (editor.groups.length || frame.layout.editor)) setLayout({ ...frame.layout, editor: editor.groups.length ? editor : null })
  })

  function newTerminal() {
    const wasOpen = frame.layout.panel
    if (!wasOpen || frame.layout.panelMin) setLayout(showPanel(frame.layout), { now: true })
    if (wasOpen || terms.tabs.length > 0) addTerminal()
  }

  const open = () => void openFolder().catch((e) => toast(String(e)))

  onMount(() => {
    void initChats()
      .catch((e) => toast(String(e)))
      .finally(() => {
        seenChat = chats.current
        chatsReady = true
      })
    if (!(sideShown && view.id === 'work')) void loadSpace().catch((e) => toast(String(e)))
    const disposers = [
      register({ id: 'view.toggleSidebar', label: 'Toggle sidebar', keys: 'Mod+B', run: () => (narrow ? (frame.overlay = !frame.overlay) : setLayout({ ...frame.layout, side: !frame.layout.side }, { now: true })) }),
      register({ id: 'view.togglePanel', label: 'Toggle panel', keys: 'Mod+J', run: () => setLayout(togglePanel(frame.layout), { now: true }) }),
      register({ id: 'view.minimizePanel', label: 'Minimize panel', run: () => setLayout(minimizePanel(frame.layout), { now: true }) }),
      register({ id: 'view.toggleChat', label: 'Toggle chat', keys: 'Mod+Alt+B', run: () => toggleRegion('chat') }),
      register({ id: 'view.minimizeChat', label: 'Minimize chat', run: () => setLayout(minimizePane(frame.layout, 'chat'), { now: true }) }),
      register({ id: 'view.toggleEditor', label: 'Toggle editor', when: () => editors.groups.length > 0, run: () => toggleRegion('editorPane') }),
      register({ id: 'view.minimizeEditor', label: 'Minimize editor', when: () => editors.groups.length > 0, run: () => setLayout(minimizePane(frame.layout, 'editorPane'), { now: true }) }),
      register({ id: 'terminal.new', label: 'New terminal', keys: 'Mod+Shift+`', run: newTerminal }),
      register({ id: 'project.open', label: 'Open folder', keys: 'Mod+O', run: open }),
      register({ id: 'file.save', label: 'Save', keys: 'Mod+S', run: () => void saveActive() }),
      register({ id: 'file.saveAs', label: 'Save as…', when: () => access.readOnly && !!activePath(editors) && canSaveAs(activePath(editors)!), run: () => void saveAs(activePath(editors)!).catch((e) => toast(String(e))) }),
      register({ id: 'file.saveAll', label: 'Save all', keys: 'Mod+Alt+S', run: () => void saveAll() }),
      register({ id: 'editor.close', label: 'Close editor', keys: 'Mod+W', when: () => !!activePath(editors), run: () => void requestClose(activePath(editors)!) }),
      register({ id: 'editor.closeOthers', label: 'Close others', when: () => !!activePath(editors), run: () => void closeOthers(editors.activeGroup, activePath(editors)!) }),
      register({ id: 'editor.closeAll', label: 'Close all', when: () => editors.groups.length > 0, run: () => void closeAllEditors() }),
      register({ id: 'editor.splitRight', label: 'Split right', keys: 'Mod+\\', when: () => !!activePath(editors), run: splitActive }),
      register({ id: 'editor.openPreview', label: 'Open preview', keys: 'Mod+Shift+V', when: () => isPreviewable(activePath(editors)), run: () => openPreview(activePath(editors)!) }),
      register({ id: 'settings.open', label: 'Settings', keys: 'Mod+,', run: toggleSettings }),
      register({ id: 'chat.new', label: 'New chat', keys: 'Mod+N', run: () => {
        closeSettings()
        void newChat().catch((e) => toast(String(e)))
      } }),
    ]
    disposers.push(register({ id: 'luau.restart', label: 'Restart Luau language server', keys: 'Mod+Alt+L', when: () => inTauri, run: () => void loadMonaco().then(() => import('../lsp/session')).then((s) => s.restartLuau()) }))
    let unwire: (() => void) | null = null
    let gone = false
    onMonaco(() => void import('../lsp/session').then((s) => (gone ? undefined : (unwire = s.wireLuau()))))
    const noReload = (e: KeyboardEvent) => {
      if (inTauri) blockReload(e)
    }
    window.addEventListener('keydown', noReload, true)
    const stop = listenCommands()
    const stopGit = startGit()
    const stopStudio = watchStudio()
    const stopSettings = watchSettings()
    const stopRules = watchRulesConflict()
    const stopNight = watchNight()
    const stopAccounts = watchAccounts()
    const stopYeet = watchYeet()
    const stopOutput = watchOutput()
    const stopPlaytest = watchPlaytest()
    const watching = startDiskWatch()
    void checkWritable().catch((e) => toast(String(e)))
    const toolsOpen = onToolsOpen((path, line) => void openFile(path, line ?? undefined).catch((e) => toast(String(e))))
    void restoreEditors(frame.layout.editor)
      .catch((e) => toast(String(e)))
      .then(() => {
        rememberTabs()
        ready = true
        if (inTauri) return
        const files = new URLSearchParams(location.search).get('open')
        for (const path of files?.split(',') ?? []) if (path) void openFile(path).catch((e) => toast(String(e)))
      })
    const closing = inTauri ? getCurrentWindow().onCloseRequested(async (e) => {
      flushLayout()
      if (!(await confirmWindowClose())) e.preventDefault()
    }) : null
    return () => {
      stop()
      window.removeEventListener('keydown', noReload, true)
      gone = true
      unwire?.()
      stopGit()
      stopStudio()
      stopSettings()
      stopRules()
      stopNight()
      stopAccounts()
      stopYeet()
      stopOutput()
      stopPlaytest()
      void watching.then((unlisten) => unlisten())
      void toolsOpen.then((unlisten) => unlisten())
      disposers.forEach((d) => d())
      void closing?.then((unlisten) => unlisten())
    }
  })
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} onkeydowncapture={windowKey} />
<svelte:document onpointerdowncapture={outside} />

<div class="frame">
  <Palette />
  <TitleBar onopen={open} />
  <div class="body" class:no-side={eff.side.mode !== 'docked'} class:settings-open={settings.open} style:--side="{eff.side.width}px">
    <Rail active={sideShown ? layout.view : null} settingsOpen={settings.open} onpick={pick} onsettings={settingsClick} />
    {#if settings.open}<Settings />{/if}
    {#if sideShown}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <aside class="side" class:over={narrow} bind:this={sideEl} aria-label={view.label} onkeydown={sideKey} onclick={sideClick} onmousedowncapture={sideDown} ondblclick={sideDouble}>
        <span class="sideclose"><IconButton icon={X} label="Close sidebar" keys="Mod+B" size={28} onclick={closeSide} /></span>
        {#if view.id === 'chats'}
          <ChatList />
        {:else if view.id === 'files'}
          <FileTree />
        {:else if view.id === 'search'}
          <SearchView />
        {:else if view.id === 'night'}
          <NightView />
        {:else if view.id === 'work'}
          <WorkspaceView />
        {:else}
          <GitView />
        {/if}
        <Resizer
          axis="x"
          label="Resize sidebar"
          value={eff.side.width}
          min={SIDE_MIN}
          max={eff.side.max}
          fallback={DEFAULT_LAYOUT.sideWidth}
          onchange={(w) => setLayout({ ...frame.layout, sideWidth: w })}
        />
      </aside>
    {/if}
    <div class="work">
      <div class="row">
        {#if eff.editor.mode === 'strip'}
          <Strip icon={PanelLeftOpen} label="Open editor" title={activeTab ? tabLabel(activeTab) : 'Editor'} onclick={showEditor} />
        {/if}
        {#if editorHas}
          <section class="editor" class:fill={!mainShown} hidden={!editorOpen} aria-label="Editor" style:width={mainShown ? `${eff.editor.width}px` : undefined} onfocusin={() => setFocus('editor')} onpointerdown={() => setFocus('editor')}>
            <EditorArea />
            {#if mainShown && editorOpen}
              <Resizer
                axis="x"
                label="Resize editor"
                value={eff.editor.width}
                min={EDITOR_MIN}
                max={eff.row - GAP - CHAT_MIN}
                fallback={Math.round(DEFAULT_LAYOUT.editorShare * eff.row)}
                onchange={(w) => setLayout({ ...frame.layout, editorShare: clampShare(w / eff.row) })}
              />
            {/if}
          </section>
        {/if}
        {#if !mainShown && !editorOpen}
          <div class="none">
            <Button onclick={showChat}>Open chat</Button>
            {#if editorHas}<Button variant="ghost" onclick={showEditor}>Open editor</Button>{/if}
          </div>
        {/if}
        <main class="main" hidden={!mainShown} onfocusin={() => setFocus('chat')} onpointerdown={() => setFocus('chat')}>
          {#if setup}<Setup />{/if}
          {#if chats.current}
            <div class="pane" hidden={setup || !chatOpen}><ChatView /></div>
          {:else if chatOpen && !setup}
            <div class="start">
              <span class="startbtns"><IconButton icon={Minus} label="Minimize" onclick={() => setLayout(minimizePane(frame.layout, 'chat'), { now: true })} /><IconButton icon={X} label="Close" keys="Mod+Alt+B" onclick={() => setLayout(closePane(frame.layout, 'chat'), { now: true })} /></span>
              <div class="intro">
                <Welcome agent="Claude Code or Codex" />
                <AgentGate start />
                <Button variant="primary" onclick={() => void newChat().catch((e) => toast(String(e)))}>New chat</Button>
              </div>
            </div>
          {/if}
        </main>
        {#if eff.chat.mode === 'strip'}
          <Strip icon={MessageSquare} label="Open chat" title={chatTitle} live={currentMeta()?.status === 'running'} onclick={showChat} />
        {/if}
      </div>
      <section class="panel" class:min={eff.panel.mode === 'strip'} hidden={eff.panel.mode === 'hidden'} aria-label="Terminal" style:height="{eff.panel.height}px">
        {#if eff.panel.mode === 'docked'}<Resizer
          axis="y"
          label="Resize panel"
          value={eff.panel.height}
          min={PANEL_MIN}
          max={eff.panel.max}
          fallback={DEFAULT_LAYOUT.panelHeight}
          onchange={(h) => setLayout({ ...frame.layout, panelHeight: h })}
        />{/if}
        <TerminalPanel />
      </section>
    </div>
  </div>
</div>

<style>
  .frame { height: 100vh; overflow: clip; display: grid; grid-template-rows: 40px 1fr; padding: 0 var(--gap) var(--gap); }
  .body { position: relative; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr); grid-template-columns: 44px var(--side) 1fr; gap: var(--gap); }
  .body.no-side, .body.settings-open { grid-template-columns: 44px 1fr; }
  .body.settings-open > .side, .body.settings-open > .work { display: none; }
  .side { position: relative; min-height: 0; display: flex; flex-direction: column; min-width: 0; background: var(--surface); border-radius: var(--r-card); padding: 8px; }
  .work { isolation: isolate; min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: var(--gap); }
  .row { flex: 1; min-height: 0; display: flex; gap: var(--gap); }
  .editor { position: relative; overflow: clip; flex: none; min-width: 0; display: flex; flex-direction: column; }
  .editor.fill { flex: 1; }
  .editor[hidden], .main[hidden], .pane[hidden] { display: none; }
  .pane { flex: 1; min-height: 0; overflow: clip; display: flex; flex-direction: column; }
  .none { flex: 1; display: flex; align-items: center; justify-content: center; gap: 8px; background: var(--surface); border-radius: var(--r-card); }
  .sideclose { position: absolute; top: 10px; right: 8px; z-index: 1; }
  .side > :global(.head) { padding-right: 36px; }
  .side.over { position: absolute; z-index: 5; top: 0; bottom: 0; left: calc(44px + var(--gap)); width: var(--side); box-shadow: 0 18px 48px rgb(0 0 0 / .5), 0 2px 8px rgb(0 0 0 / .3); }
  .panel.min { padding: 0 12px; overflow: hidden; }
  .main { container-type: inline-size; overflow: clip; flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; background: var(--surface); border-radius: var(--r-card); }
  .start { position: relative; flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; }
  .panel { position: relative; flex: none; background: var(--surface); border-radius: var(--r-card); padding: 4px 12px 8px; }
  .startbtns { position: absolute; top: 8px; right: 8px; display: flex; gap: 2px; }
  .intro { width: min(560px, calc(100% - 48px)); display: flex; flex-direction: column; align-items: flex-start; gap: 16px; }
  .intro > :global(.card) { align-self: stretch; margin: 0; }
</style>


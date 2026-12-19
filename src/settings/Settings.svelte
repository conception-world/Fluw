<script module lang="ts">
  import { FileText, Gift, GitBranch, Keyboard, LayoutGrid, MessageSquareText, Moon, Palette, Plug, RefreshCw, SquareTerminal, User, Wand } from '@lucide/svelte'
  import type { Component } from 'svelte'
  import type { IconComponent } from '../ui/types'
  import { register } from '../lib/commands.svelte'
  import { openSettings } from './store.svelte'
  import AccountsSection from './AccountsSection.svelte'
  import FreeSection from './FreeSection.svelte'
  import AutoSection from './AutoSection.svelte'
  import ConversationsSection from './ConversationsSection.svelte'
  import NightSection from './NightSection.svelte'
  import AppearanceSection from './AppearanceSection.svelte'
  import EditorSection from './EditorSection.svelte'
  import GitSection from './GitSection.svelte'
  import AppsSection from './AppsSection.svelte'
  import IntegrationsSection from './IntegrationsSection.svelte'
  import RulesSection from './RulesSection.svelte'
  import ShortcutsSection, { offCount, restoreDefaults, turnAllOff } from './ShortcutsSection.svelte'
  import UpdatesSection from './UpdatesSection.svelte'
  import { accountCount } from '../accounts/accounts.svelte'
  import { free } from '../free/free.svelte'
  import { canSignIn, checkGh, getGh, gh, signInGh } from './gh.svelte'

  export type SettingsSection = {
    id: string
    label: string
    icon: IconComponent
    component: Component
    keywords: string[]
    count?: () => number | string | null
  }

  export const SECTIONS: SettingsSection[] = [
    { id: 'accounts', label: 'Accounts', icon: User, component: AccountsSection, count: accountCount, keywords: ['Claude Code', 'Codex', 'Sign in', 'Switch at', 'limit', 'plan', 'usage', 'When every account is at its limit'] },
    { id: 'free', label: 'Free models', icon: Gift, component: FreeSection, count: () => (free.loaded ? free.keys.length : null), keywords: ['key', 'router', 'Favorite models', "Fluw's own tasks"] },
    { id: 'auto', label: 'Auto', icon: Wand, component: AutoSection, keywords: ['operator', 'rules', 'agent'] },
    { id: 'conversations', label: 'Conversations', icon: MessageSquareText, component: ConversationsSection, keywords: ['Warn after', 'tokens', 'long chat'] },
    { id: 'night', label: 'Night', icon: Moon, component: NightSection, keywords: ['Start at', 'Stop at usage', 'Run for at most', 'queue', 'tonight'] },
    { id: 'appearance', label: 'Appearance', icon: Palette, component: AppearanceSection, keywords: ['Interface size', 'zoom', 'Code size', 'font'] },
    { id: 'editor', label: 'Editor and terminal', icon: SquareTerminal, component: EditorSection, keywords: ['Tab size', 'indent', 'Word wrap', 'Shell', 'PowerShell', 'Command Prompt', 'Git Bash'] },
    { id: 'git', label: 'Git', icon: GitBranch, component: GitSection, keywords: ['Name', 'Email', 'identity', 'commit', 'GitHub CLI', 'gh', 'Sign in'] },
    { id: 'apps', label: 'Apps', icon: LayoutGrid, component: AppsSection, keywords: ['Yeet', 'Studio MCP', 'Roblox Studio', 'Pair', 'Connect'] },
    { id: 'integrations', label: 'Integrations', icon: Plug, component: IntegrationsSection, keywords: ['MCP', 'servers', 'Roblox Studio', 'Blender', 'connection'] },
    { id: 'rules', label: 'Rules', icon: FileText, component: RulesSection, keywords: ['CLAUDE.md', 'AGENTS.md', 'mirror', 'instructions'] },
    { id: 'shortcuts', label: 'Shortcuts', icon: Keyboard, component: ShortcutsSection, count: () => (offCount() ? `${offCount()} off` : null), keywords: ['keyboard', 'keys', 'hotkeys', 'bindings', 'Turn all off', 'Restore defaults'] },
    { id: 'updates', label: 'Updates', icon: RefreshCw, component: UpdatesSection, keywords: ['version', 'Check now', 'Install and restart', 'release', 'update'] },
  ]

  for (const s of SECTIONS) register({ id: `settings.${s.id}`, label: `Settings: ${s.label}`, run: () => openSettings(s.id) })
  register({ id: 'gh.signIn', label: 'GitHub CLI: Sign in', when: () => canSignIn(gh.state), run: signInGh })
  register({ id: 'gh.get', label: 'GitHub CLI: Get GitHub CLI', when: () => gh.state === 'missing', run: getGh })
  register({ id: 'gh.check', label: 'GitHub CLI: Check again', run: () => void checkGh() })
  register({ id: 'shortcuts.restoreDefaults', label: 'Reset all shortcuts', run: () => void restoreDefaults() })
  register({ id: 'shortcuts.turnAllOff', label: 'Turn all shortcuts off', run: () => void turnAllOff() })
</script>

<script lang="ts">
  import { Search } from '@lucide/svelte'
  import { onMount, tick, untrack } from 'svelte'
  import { tip } from '../ui/tip'
  import { closeSettings, settings } from './store.svelte'
  import { findRanges, findSections, findWords } from './find'

  const HIGHLIGHT = 'settings-find'

  let root = $state<HTMLElement>()
  let page = $state<HTMLElement>()
  let current = $state(SECTIONS[0].id)
  const query = $derived(settings.query)
  let compact = $state(false)
  let texts = $state<Record<string, string>>({})
  let version = $state(0)

  const shown = $derived(findSections(SECTIONS.map((s) => ({ ...s, keywords: [...s.keywords, texts[s.id] ?? ''] })), query))
  const ids = $derived(new Set(shown.map((s) => s.id)))

  function go(id: string) {
    if (!ids.has(id)) settings.query = ''
    current = id
    void tick().then(() => page?.querySelector(`#${id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' }))
  }

  $effect(() => {
    const id = settings.section
    if (!id || !page) return
    go(id)
    settings.section = null
  })

  $effect(() => {
    void query
    untrack(() => {
      if (page) page.scrollTop = 0
      if (shown.length && !ids.has(current)) current = shown[0].id
    })
  })

  const textOf = (el: Element): string => {
    const parts: string[] = []
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n = walker.nextNode(); n; n = walker.nextNode()) if (n.textContent?.trim()) parts.push(n.textContent.trim())
    return parts.join(' ')
  }

  function readTexts() {
    const next = Object.fromEntries(SECTIONS.map((s) => [s.id, page?.querySelector(`#${s.id}`) ? textOf(page.querySelector(`#${s.id}`)!) : '']))
    if (SECTIONS.some((s) => next[s.id] !== texts[s.id])) {
      texts = next
      version++
    }
  }

  $effect(() => {
    const words = findWords(query)
    void ids
    void version
    if (!root || typeof CSS === 'undefined' || !('highlights' in CSS)) return
    const ranges: Range[] = []
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    if (words.length)
      for (let n = walker.nextNode(); n; n = walker.nextNode())
        for (const [start, end] of findRanges(n.textContent ?? '', words)) {
          const r = document.createRange()
          r.setStart(n, start)
          r.setEnd(n, end)
          ranges.push(r)
        }
    CSS.highlights.set(HIGHLIGHT, new Highlight(...ranges))
    return () => CSS.highlights.delete(HIGHLIGHT)
  })

  onMount(() => {
    settings.query = ''
    const seen = new Set<string>()
    const observer = new IntersectionObserver(
      (entries) => {
        for (const e of entries) (e.isIntersecting ? seen.add(e.target.id) : seen.delete(e.target.id))
        const first = SECTIONS.find((s) => seen.has(s.id))
        if (first) current = first.id
      },
      { root: page, rootMargin: '0px 0px -60% 0px' },
    )
    for (const s of SECTIONS) {
      const el = page?.querySelector(`#${s.id}`)
      if (el) observer.observe(el)
    }
    const sizes = new ResizeObserver(() => (compact = !!root && root.clientWidth < 760))
    sizes.observe(root!)
    let frame = 0
    const changes = new MutationObserver(() => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(readTexts)
    })
    changes.observe(page!, { childList: true, subtree: true, characterData: true })
    readTexts()
    return () => {
      observer.disconnect()
      sizes.disconnect()
      changes.disconnect()
      cancelAnimationFrame(frame)
    }
  })

  function onfind(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !query) return
    e.preventDefault()
    e.stopPropagation()
    settings.query = ''
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && !e.defaultPrevented && closeSettings()} />

<div class="settings" class:compact bind:this={root}>
  <nav class="nav" aria-label="Settings sections">
    <div class="top">
      <h1>Settings</h1>
      <label class="find" class:on={!!query} use:tip={compact && !query ? 'Search settings' : ''}>
        <Search size={14} strokeWidth={1.5} />
        <input type="text" placeholder="Search settings" aria-label="Search settings" spellcheck="false" bind:value={settings.query} onkeydown={onfind} />
      </label>
    </div>
    <div class="list">
      {#each shown as s (s.id)}
        {@const Icon = s.icon}
        {@const count = s.count?.()}
        <a
          href="#{s.id}"
          class:on={current === s.id}
          aria-current={current === s.id ? 'true' : undefined}
          aria-label={compact ? s.label : undefined}
          use:tip={compact ? s.label : ''}
          onclick={(e) => {
            e.preventDefault()
            go(s.id)
          }}
        >
          <Icon size={16} strokeWidth={1.5} /><span class="label">{s.label}</span>{#if count != null}<span class="n">{count}</span>{/if}
        </a>
      {/each}
    </div>
  </nav>
  <main class="page" bind:this={page}>
    <div class="col">
      {#each SECTIONS as s (s.id)}
        {@const Body = s.component}
        <div class="sec" id={s.id} hidden={!ids.has(s.id)}><Body /></div>
      {/each}
      {#if !shown.length}<p class="none">No settings match “{query.trim()}”</p>{/if}
    </div>
  </main>
</div>

<style>
  .settings { background: var(--surface); border-radius: var(--r-card); min-width: 0; min-height: 0; display: grid; grid-template-columns: 220px minmax(0, 1fr); overflow: hidden; }
  .nav { min-height: 0; padding: 16px 8px 8px; display: flex; flex-direction: column; }
  .top { flex: none; position: relative; z-index: 2; }
  h1 { font-size: 13px; font-weight: 500; margin: 0 8px 10px; white-space: nowrap; }
  .find { display: flex; align-items: center; gap: 8px; height: 32px; margin: 0 0 8px; padding: 0 10px; border-radius: var(--r-ctl); background: var(--well); box-shadow: inset 0 0 0 1px var(--hair); color: var(--t3); cursor: text; transition: width var(--fast) var(--ease); }
  .find:focus-within { box-shadow: inset 0 0 0 1px var(--acc); }
  .find :global(svg) { flex: none; }
  .find input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: none; color: var(--t1); font: inherit; outline: none; }
  .find input::placeholder { color: var(--t3); }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
  a { flex: none; display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 10px; border-radius: var(--r-ctl); color: var(--t2); text-decoration: none; white-space: nowrap; transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  a :global(svg) { flex: none; }
  a:hover, a.on { background: var(--raised); color: var(--t1); }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .n { margin-left: auto; font: 12px var(--font-code); color: var(--t3); }
  .page { min-height: 0; overflow: auto; padding: 24px 32px 64px; }
  .col { max-width: 760px; container-type: inline-size; }
  .sec[hidden] { display: none; }
  .none { margin: 0; color: var(--t3); }
  .compact { grid-template-columns: 48px minmax(0, 1fr); }
  .compact .nav { padding: 12px 8px 8px; }
  .compact h1 { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .compact .find { width: 32px; padding: 0 9px; gap: 0; }
  .compact .find.on :global(svg) { color: var(--acc-t); }
  .compact .find:focus-within { width: 240px; gap: 8px; background: var(--raised); box-shadow: inset 0 0 0 1px var(--acc), 0 8px 24px rgb(0 0 0 / .4); }
  .compact a { justify-content: center; padding: 0; }
  .compact .label, .compact .n { display: none; }
  .compact .page { padding: 16px 20px 48px; }
  :global(::highlight(settings-find)) { background-color: color-mix(in srgb, var(--acc) 45%, transparent); color: var(--t1); }
</style>

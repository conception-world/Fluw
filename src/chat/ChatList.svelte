<script lang="ts">
  import { Moon, Plus } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { project } from '../lib/ipc'
  import { inbox, nightNote, nightResults } from './inbox'
  import { clearNightReport, night } from './night.svelte'
  import { settings } from '../settings/store.svelte'
  import { chats, confirmRemove, newChat, openChat, renameChat } from './state.svelte'
  import RenameField from './RenameField.svelte'
  import StatusDot from './StatusDot.svelte'
  import { dayLabel } from './text'
  import type { ChatMeta } from './types'

  type Look = 'day' | 'inbox' | 'tonight' | 'night'

  let editing = $state<string | null>(null)
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const box = $derived(inbox(chats.list, night.items, night.report, project ?? '', settings.value.night.start))
  const ran = $derived(nightResults(night.report, project ?? ''))

  const groups = $derived.by(() => {
    const now = Date.now()
    const out: { label: string; items: ChatMeta[] }[] = []
    for (const c of box.rest) {
      const label = dayLabel(c.created, now)
      const last = out.at(-1)
      if (last?.label === label) last.items.push(c)
      else out.push({ label, items: [c] })
    }
    return out
  })

  const fail = (e: unknown) => toast(String(e))

  const edit = (c: ChatMeta) => (editing = c.id)
  const del = (c: ChatMeta) => void confirmRemove(c.id).catch(fail)

  const clearItem: MenuItem = { label: 'Clear night report', run: () => void clearNightReport().catch(fail) }

  function context(e: MouseEvent, c: ChatMeta, look: Look) {
    e.preventDefault()
    const items: MenuItem[] = [{ label: 'Rename', run: () => edit(c) }, { label: 'Delete', run: () => del(c) }]
    if (look === 'night') items.push({ separator: true }, clearItem)
    menu = { x: e.clientX, y: e.clientY, items }
  }

  function sectionMenu(e: MouseEvent, id: string) {
    if (id !== 'night') return
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, items: [clearItem] }
  }
</script>

<div class="head">
  <h2>Chats</h2>
  <IconButton icon={Plus} label="New chat" keys="Mod+N" size={28} onclick={() => void newChat().catch(fail)} />
</div>
{#snippet row(c: ChatMeta, look: Look)}
  {@const result = look === 'night' ? ran.get(c.id) : undefined}
  {@const note = result ? nightNote(result, settings.value.night.ceiling) : null}
  {@const line = note ? note.line || c.summary : look === 'inbox' ? c.summary : ''}
  {@const two = !!line}
  <div
    class="chat"
    class:two
    class:on={c.id === chats.current}
    data-pick
    role="button"
    tabindex="0"
    onclick={() => void openChat(c.id).catch(fail)}
    onkeydown={(e) => {
      if ((e.key !== 'Enter' && e.key !== ' ') || e.target !== e.currentTarget) return
      e.preventDefault()
      void openChat(c.id).catch(fail)
    }}
    oncontextmenu={(e) => context(e, c, look)}
  >
    <StatusDot chat={c} tone={note?.dot} />
    {#if editing === c.id}
      <RenameField title={c.title} onsave={(t) => void renameChat(c.id, t).catch(fail)} ondone={() => (editing = null)} />
    {:else}
      <span class="name" role="presentation" title={c.title} ondblclick={() => edit(c)}>{c.title}</span>
    {/if}
    {#if look === 'tonight'}
      <span class="moon"><Moon size={14} strokeWidth={1.5} /></span>
    {:else if note?.stopped || (look === 'inbox' && c.status === 'error')}
      <span class="count">stopped</span>
    {:else}
      <span class="count">
        {#if c.added || c.removed}
          <span class={c.added ? 'a' : 'z'}>+{c.added}</span> <span class={c.removed ? 'd' : 'z'}>−{c.removed}</span>
        {:else}
          <span class="z">no changes</span>
        {/if}
      </span>
    {/if}
    {#if two}
      <span class="sum" title={line}>{line}</span>
    {/if}
  </div>
{/snippet}

<div class="list">
  {#each box.sections as s (s.id)}
    <div class="group" role="presentation" oncontextmenu={(e) => sectionMenu(e, s.id)}>
      {#if s.id === 'night'}<Moon size={14} strokeWidth={1.5} />{/if}{s.label}<span class="n">{s.items.length}</span>
    </div>
    {#each s.items as c (c.id)}
      {@render row(c, s.id === 'tonight' || s.id === 'night' ? s.id : 'inbox')}
    {/each}
  {/each}
  {#each groups as g}
    <div class="group">{g.label}</div>
    {#each g.items as c (c.id)}
      {@render row(c, 'day')}
    {/each}
  {/each}
</div>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Chat" onclose={() => (menu = null)} />
{/if}

<style>
  .head { display: flex; align-items: center; justify-content: space-between; height: 32px; padding: 0 4px 0 8px; }
  h2 { margin: 0; font: 500 13px/20px var(--font-ui); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .group { display: flex; align-items: center; gap: 6px; margin: 16px 8px 4px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .group:first-child { margin-top: 8px; }
  .n { margin-left: auto; font-family: var(--font-code); font-variant-numeric: tabular-nums; }
  .chat {
    display: grid;
    grid-template-columns: 6px minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 10px;
    min-height: 36px;
    padding: 0 8px;
    border-radius: var(--r-ctl);
    font-size: 13px;
    color: var(--t2);
    cursor: default;
    transition: background-color var(--fast) var(--ease);
  }
  .chat + .chat { margin-top: 2px; }
  .chat:hover { background: var(--raised); }
  .chat.on { background: var(--raised); color: var(--t1); box-shadow: inset 0 1px 0 rgb(255 255 255 / .06); }
  .chat.two { align-items: start; padding-top: 6px; padding-bottom: 6px; }
  .chat.two :global(.dot) { margin-top: 7px; }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sum { min-width: 0; grid-column: 2 / 4; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; line-height: 16px; color: var(--t3); }
  .moon { display: flex; color: var(--t3); }
  .count { font: 12px/16px var(--font-code); white-space: nowrap; font-variant-numeric: tabular-nums; color: var(--t3); }
  .a { color: var(--good); }
  .d { color: var(--bad); }
  .z { color: var(--t3); }
</style>

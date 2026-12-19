<script lang="ts">
  import { Moon, Send, Settings, X } from '@lucide/svelte'
  import Menu from '../ui/Menu.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { project } from '../lib/ipc'
  import { night, removeNight, sendNightNow } from './night.svelte'
  import { openChat } from './state.svelte'
  import { openSettings, settings } from '../settings/store.svelte'
  import type { NightItem } from './types'

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const fail = (e: unknown) => toast(String(e))
  const sendNow = (id: string) => void sendNightNow(id).catch(fail)
  const remove = (id: string) => void removeNight(id).catch(fail)

  const key = (p: string) => p.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()
  const here = (n: NightItem) => key(n.project) === key(project ?? '')
  const folder = (p: string) => p.replace(/\\/g, '/').replace(/\/+$/, '').split('/').pop()
  const open = (n: NightItem) => {
    if (here(n)) void openChat(n.chat).catch(fail)
  }

  const plan = $derived(`Starts at ${settings.value.night.start}, stops at ${settings.value.night.ceiling}% usage or after ${settings.value.night.hours} h`)

  function context(e: MouseEvent, n: NightItem) {
    e.preventDefault()
    const items: MenuItem[] = [
      { label: 'Send now', run: () => sendNow(n.id) },
      { label: 'Remove', run: () => remove(n.id) },
    ]
    if (here(n)) items.unshift({ label: 'Open chat', run: () => open(n) }, { separator: true })
    menu = { x: e.clientX, y: e.clientY, items }
  }
</script>

<div class="head">
  <h2>Tonight</h2>
  <IconButton icon={Settings} label="Night settings" size={28} onclick={() => openSettings('night')} />
</div>
<p class="plan">{plan}</p>

<div class="list">
  {#each night.items as n, i (n.id)}
    <div
      class="item"
      data-pick
      role="button"
      tabindex="0"
      onclick={() => open(n)}
      onkeydown={(e) => {
        if ((e.key !== 'Enter' && e.key !== ' ') || e.target !== e.currentTarget) return
        e.preventDefault()
        open(n)
      }}
      oncontextmenu={(e) => context(e, n)}
    >
      <span class="i">{i + 1}</span>
      <span class="name" title={n.title}>{n.title}</span>
      <span class="acts">
        <IconButton icon={Send} label="Send now" size={28} onclick={(e) => (e.stopPropagation(), sendNow(n.id))} />
        <IconButton icon={X} label="Remove" size={28} onclick={(e) => (e.stopPropagation(), remove(n.id))} />
      </span>
      <span class="text" title={n.text}>{here(n) ? '' : `${folder(n.project)} · `}{n.text}</span>
    </div>
  {:else}
    <div class="empty">
      <Moon size={16} strokeWidth={1.5} />
      <p>Nothing queued. Turn on the moon in the message box to queue a message for tonight</p>
    </div>
  {/each}
</div>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Night message" onclose={() => (menu = null)} />
{/if}

<style>
  .head { display: flex; align-items: center; justify-content: space-between; height: 32px; padding: 0 4px 0 8px; }
  h2 { margin: 0; font: 500 13px/20px var(--font-ui); }
  .plan { margin: 0 8px 8px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .item {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 8px;
    min-height: 36px;
    padding: 6px 8px;
    border-radius: var(--r-ctl);
    font-size: 13px;
    color: var(--t2);
    cursor: default;
    transition: background-color var(--fast) var(--ease);
  }
  .item + .item { margin-top: 2px; }
  .item:hover, .item:focus-within { background: var(--raised); }
  .i { font: 12px/16px var(--font-code); font-variant-numeric: tabular-nums; color: var(--t3); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t1); }
  .acts { display: flex; gap: 2px; margin: -4px -4px -4px 0; opacity: 0; transition: opacity var(--fast) var(--ease); }
  .item:hover .acts, .item:focus-within .acts { opacity: 1; }
  .text { min-width: 0; grid-column: 2 / 4; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; line-height: 16px; color: var(--t3); }
  .empty { display: flex; gap: 8px; margin: 8px; color: var(--t3); font-size: 12px; line-height: 16px; }
  .empty p { margin: 0; }
</style>

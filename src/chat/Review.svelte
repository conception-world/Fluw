<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Check, RefreshCw } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import type { MenuItem } from '../lib/menu'
  import { presentReply } from './ipc'
  import { chats } from './state.svelte'
  import { baseName } from './view'
  import type { Present } from './types'

  let {
    present,
    picked,
    label = '',
    unused = '',
    meta,
    children,
  }: { present: Present; picked: string; label?: string; unused?: string; meta: string; children: Snippet } = $props()

  type Action = 'keep' | 'again'

  let busy = $state<Action | ''>('')
  let error = $state('')
  let asking = $state(false)
  let note = $state('')
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const open = $derived(present.state === 'open')
  const answer = $derived(present.answer)
  const folder = $derived(present.paths[0]?.replace(/[\\/][^\\/]*$/, '') ?? '')
  const which = $derived(label ? ` ${label}` : '')

  async function act(action: Action) {
    const id = chats.current
    if (!id || busy) return
    busy = action
    error = ''
    try {
      await presentReply(id, present.requestId, action, action === 'again' ? undefined : picked, action === 'again' ? note : undefined)
    } catch (e) {
      error = String(e)
      busy = ''
    }
  }

  const again = () => (asking ? void act('again') : (asking = true))

  function noteKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault()
      void act('again')
    } else if (e.key === 'Escape') {
      e.preventDefault()
      asking = false
    }
  }

  function context(e: MouseEvent) {
    if (!open) return
    e.preventDefault()
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: `Keep${which}`, run: () => void act('keep'), disabled: !!busy },
        { label: 'Again', run: () => (asking = true), disabled: !!busy },
      ],
    }
  }

  const focus = (el: HTMLElement) => el.focus()
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="gen" oncontextmenu={context}>
  <div class="head">
    <b>{present.title}</b>
    <span class="meta">{meta}</span>
    <span class="folder" title={folder}>{folder}</span>
  </div>
  {@render children()}
  {#if open}
    {#if asking}
      <input class="free" placeholder="What should change?" bind:value={note} onkeydown={noteKey} use:focus />
    {/if}
    <div class="foot">
      <Button variant="primary" icon={Check} disabled={!!busy} onclick={() => void act('keep')}>Keep{which}</Button>
      <Button icon={RefreshCw} disabled={!!busy} onclick={again}>Again</Button>
      <span class="grow"></span>
      {#if unused}<span class="unused">{unused} not used</span>{/if}
    </div>
  {/if}
  {#if error && !answer}<span class="error" role="alert">{error}</span>{/if}
</div>
{#if answer?.action === 'keep'}
  <div class="done"><Check size={14} strokeWidth={1.5} /><span>Kept <b>{baseName(answer.picked ?? '')}</b></span></div>
{:else if answer?.action === 'again'}
  <div class="done again"><RefreshCw size={14} strokeWidth={1.5} /><span>Asked for new options{answer.note ? `: ${answer.note}` : ''}</span></div>
{:else if present.state === 'expired'}
  <div class="done again">The review ended without a pick</div>
{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={present.title} onclose={() => (menu = null)} />
{/if}

<style>
  .gen { border-radius: var(--r-card); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); padding: 12px; display: flex; flex-direction: column; gap: 12px; }
  .head { display: flex; align-items: center; gap: 8px; font-size: 12px; line-height: 20px; color: var(--t3); min-width: 0; }
  .head b { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; font-size: 13px; color: var(--t1); }
  .meta { flex: none; }
  .folder { flex: 1; min-width: 0; text-align: right; font-family: var(--font-code); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .foot { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .grow { flex: 1; }
  .unused { font-size: 12px; color: var(--t3); }
  .error { font-size: 12px; line-height: 16px; color: var(--bad); overflow-wrap: anywhere; }
  .free { height: 32px; padding: 0 12px; border-radius: var(--r-ctl); border: 0; outline: none; background: var(--well); color: var(--t1); font-size: 13px; }
  .free::placeholder { color: var(--t3); }
  .free:focus-visible { box-shadow: inset 0 0 0 1px var(--acc-t); }
  .done { display: flex; align-items: center; gap: 8px; font-size: 12.5px; line-height: 20px; color: var(--t2); }
  .done > :global(svg) { flex: none; color: var(--good); }
  .done.again > :global(svg) { color: var(--t3); }
  .done b { font-weight: 500; color: var(--t1); }
</style>

<script lang="ts">
  import { Ellipsis, Minus, X } from '@lucide/svelte'
  import { frame, setLayout } from '../frame/layout.svelte'
  import { closePane, minimizePane } from '../lib/layout'
  import Menu from '../ui/Menu.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { chats, confirmRemove, conv, currentMeta, gitKnownMissing, renameChat } from './state.svelte'
  import { chatRemote, openUrl } from './ipc'
  import { accountLabel, metaLine, statusLabel } from './text'
  import { accounts } from '../accounts/accounts.svelte'
  import Button from '../ui/Button.svelte'
  import Tally from './Tally.svelte'
  import { tip } from '../ui/tip'
  import { defaultBase } from '../review/review'
  import { openReview } from '../review/review.svelte'
  import RenameField from './RenameField.svelte'
  import StatusDot from './StatusDot.svelte'

  let { raw, ontoggleraw }: { raw: boolean; ontoggleraw: () => void } = $props()

  let editing = $state(false)
  let width = $state(Infinity)
  const narrow = $derived(width < 560)
  let menu = $state<{ x: number; y: number; anchor: number; items: MenuItem[] } | null>(null)

  const chat = $derived(currentMeta())
  const status = $derived(chat ? statusLabel(chat, conv.value.items.some((i) => i.kind === 'user')) : '')
  const meta = $derived(chat ? [accountLabel(chat, accounts.list), metaLine(chat, chats.models)].filter(Boolean).join(' \u00b7 ') : '')

  const canReview = $derived(!gitKnownMissing() && defaultBase(conv.value.items, chat?.reviewBase ?? null) !== null)

  const fail = (e: unknown) => toast(String(e))
  const copy = (text: string) => void navigator.clipboard.writeText(text).then(() => toast('Copied'), fail)

  function open(e: MouseEvent) {
    if (!chat) return
    const id = chat.id
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const info = meta
    menu = {
      x: r.right,
      y: r.bottom + 4,
      anchor: r.height + 8,
      items: [
        ...(narrow
          ? [
              ...(info ? [{ label: info, disabled: true, run: () => {} }] : []),
              { label: 'Minimize', run: () => setLayout(minimizePane(frame.layout, 'chat'), { now: true }) },
              { label: 'Close', keys: 'Mod+Alt+B', run: () => setLayout(closePane(frame.layout, 'chat'), { now: true }) },
              { separator: true as const },
            ]
          : []),
        { label: 'Rename', run: () => (editing = true) },
        { label: 'Remote control', checked: !!chat.remoteUrl, run: () => void chatRemote(id, !chat.remoteUrl).catch(fail) },
        { label: 'Raw view', checked: raw, run: ontoggleraw },
        { label: 'Review changes', disabled: !canReview, run: () => void openReview().catch(fail) },
        { separator: true },
        { label: 'Delete', run: () => void confirmRemove(id).catch(fail) },
      ],
    }
  }
</script>

{#if chat}
  <header class="head" bind:clientWidth={width}>
    {#if editing}
      <RenameField title={chat.title} onsave={(t) => void renameChat(chat.id, t).catch(fail)} ondone={() => (editing = false)} />
    {:else}
      <h1 role="presentation" ondblclick={() => (editing = true)}>{chat.title}</h1>
    {/if}
    {#if status && !narrow}<span class="status"><StatusDot {chat} /><span class="label">{status}</span></span>{/if}
    {#if meta && !narrow}<span class="meta">{meta}</span>{/if}
    <span class="grow"></span>
    {#if (chat.added > 0 || chat.removed > 0) && !narrow}
      <span use:tip={'Review changes'}>
        <Button variant="ghost" disabled={!canReview} onclick={() => void openReview().catch(fail)}>
          <Tally added={chat.added} removed={chat.removed} />
        </Button>
      </span>
    {/if}
    <IconButton icon={Ellipsis} label="More" onclick={open} />
    <IconButton icon={Minus} label="Minimize" onclick={() => setLayout(minimizePane(frame.layout, 'chat'), { now: true })} />
    <IconButton icon={X} label="Close" keys="Mod+Alt+B" onclick={() => setLayout(closePane(frame.layout, 'chat'), { now: true })} />
  </header>
  {#if chat.remoteUrl}
    {@const url = chat.remoteUrl}
    <div class="remote">
      <span>Remote control is on</span>
      <button type="button" class="url" onclick={() => void openUrl(url).catch(fail)}>{url}</button>
      <button type="button" class="copy" onclick={() => copy(url)}>Copy</button>
    </div>
  {/if}
{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} anchor={menu.anchor} align="end" label="Chat actions" onclose={() => (menu = null)} />
{/if}

<style>
  .head { display: flex; align-items: center; gap: 12px; height: 52px; padding: 0 12px 0 24px; flex: none; min-width: 0; overflow: hidden; }
  h1 { margin: 0; flex: 0 1 auto; max-width: 100%; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 500 15px/20px var(--font-ui); }
  .head :global(input) { font: 500 15px/20px var(--font-ui); height: 28px; }
  .status { flex: none; display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--t2); white-space: nowrap; }
  .meta { min-width: 0; overflow: hidden; text-overflow: ellipsis; font: 12px/16px var(--font-code); color: var(--t3); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .grow { flex: 1; }
  .remote { display: flex; align-items: center; gap: 8px; padding: 0 24px 8px; font-size: 12px; line-height: 16px; color: var(--t3); flex: none; }
  .url { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 12px/16px var(--font-code); color: var(--t2); }
  .url:hover { color: var(--t1); }
  .copy { height: 20px; padding: 0 6px; border-radius: var(--r-key); color: var(--t3); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .copy:hover { background: var(--raised); color: var(--t1); }
</style>

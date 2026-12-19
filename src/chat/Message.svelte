<script lang="ts">
  import { AlertTriangle, ChevronDown, ChevronRight, Copy, FileText, History, Info, Pencil, RotateCcw, XCircle } from '@lucide/svelte'
  import { convertFileSrc } from '@tauri-apps/api/core'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { openSettings } from '../settings/store.svelte'
  import { toast } from '../ui/toast.svelte'
  import { inTauri, project } from '../lib/ipc'
  import { inline, markdown } from './text'
  import { fileTarget } from './view'
  import { openPath, openUrl } from './ipc'
  import { canSendNow, currentMeta, draft, send } from './state.svelte'
  import { restoreFrom } from '../review/review.svelte'
  import type { Attachment, Item } from './types'

  type Props = { item: Extract<Item, { kind: 'user' | 'text' | 'thinking' | 'notice' }>; files: string[]; last?: boolean; label?: string }
  let { item, files, last = false, label = 'Thought' }: Props = $props()

  let open = $state(false)
  let broken = $state<Record<string, boolean>>({})

  const fail = (e: unknown) => toast(String(e))
  const copy = (text: string) => void navigator.clipboard.writeText(text).then(() => toast('Copied'), fail)
  const src = (a: Attachment) => (inTauri ? convertFileSrc(a.path) : a.path)

  function edit(text: string, attachments: Attachment[]) {
    draft.text = text
    draft.attachments = [...attachments]
  }

  function click(e: MouseEvent) {
    const el = e.target as HTMLElement
    const button = el.closest('button.copy')
    if (button) {
      copy(button.parentElement?.querySelector('code')?.textContent ?? '')
      return
    }
    const a = el.closest('a')
    if (!a) return
    e.preventDefault()
    const href = a.getAttribute('href') ?? ''
    const path = fileTarget(href, files, project ?? '')
    if (path) void openPath(path).catch(fail)
    else if (/^https?:/i.test(href)) void openUrl(href).catch(fail)
  }
</script>

{#if item.kind === 'user'}
  {@const user = item}
  <div class="turn">
    <div class="user">
      {#if user.attachments.length}
        <div class="files">
          {#each user.attachments as a (a.path)}
            {#if a.image && !broken[a.path]}
              <img src={src(a)} alt={a.name} onerror={() => (broken[a.path] = true)} />
            {:else}
              <span class="file" title={a.name}><FileText size={14} strokeWidth={1.5} />{a.name}</span>
            {/if}
          {/each}
        </div>
      {/if}
      {#if user.text}<div class="text">{user.text}</div>{/if}
    </div>
    <div class="actions">
      <IconButton icon={Copy} label="Copy" size={28} onclick={() => copy(user.text)} />
      {#if last}
        <IconButton icon={Pencil} label="Edit" size={28} onclick={() => edit(user.text, user.attachments)} />
        <IconButton icon={RotateCcw} label="Resend" size={28} onclick={() => void send(user.text, user.attachments).catch(fail)} />
      {/if}
      {#if user.checkpoint}
        {@const checkpoint = user.checkpoint}
        <IconButton
          icon={History}
          label="Restore to here"
          hint="Stop the agent first"
          disabled={!canSendNow(currentMeta()?.status)}
          size={28}
          onclick={() => void restoreFrom(checkpoint, user.text).catch(fail)}
        />
      {/if}
    </div>
  </div>
{:else if item.kind === 'text'}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="answer" onclick={click}>{@html markdown(item.text)}</div>
{:else if item.kind === 'thinking'}
  <div class="steps">
    <button class="step fold" aria-expanded={open} onclick={() => (open = !open)}>
      {#if open}<ChevronDown size={14} strokeWidth={1.5} />{:else}<ChevronRight size={14} strokeWidth={1.5} />{/if}{label}
    </button>
    {#if open}<div class="thought">{item.text}</div>{/if}
  </div>
{:else}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="notice" onclick={click}>
    {#if item.tone === 'bad'}<XCircle size={16} strokeWidth={1.5} class="bad" />
    {:else if item.tone === 'warn'}<AlertTriangle size={16} strokeWidth={1.5} class="warn" />
    {:else}<Info size={16} strokeWidth={1.5} class="info" />{/if}
    <span>{@html inline(item.text)}</span>
    {#if item.action === 'free'}<Button onclick={() => openSettings('free')}>Open Free models</Button>{/if}
  </div>
{/if}

<style>
  .turn { position: relative; align-self: flex-end; max-width: 80%; display: flex; flex-direction: column; align-items: flex-end; }
  .user { padding: 8px 12px; border-radius: var(--r-card); background: var(--raised); color: var(--t1); display: flex; flex-direction: column; gap: 8px; user-select: text; min-width: 0; }
  .text { white-space: pre-wrap; overflow-wrap: anywhere; }
  .files { display: flex; flex-wrap: wrap; gap: 8px; }
  .files img { width: 64px; height: 64px; object-fit: cover; border-radius: var(--r-ctl); }
  .file { display: inline-flex; align-items: center; gap: 4px; height: 24px; max-width: 220px; min-width: 0; padding: 0 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; border-radius: 6px; background: var(--fill); font-size: 12px; color: var(--t2); }
  .actions { position: absolute; top: 100%; right: 0; z-index: 1; display: flex; opacity: 0; pointer-events: none; }
  .turn:hover .actions, .turn:focus-within .actions { opacity: 1; pointer-events: auto; }

  .answer { user-select: text; overflow-wrap: anywhere; }
  .answer :global(p) { margin: 0 0 8px; }
  .answer :global(p:last-child) { margin: 0; }
  .answer :global(ul), .answer :global(ol) { margin: 0 0 8px; padding-left: 24px; }
  .answer :global(a) { color: var(--acc-t); text-decoration: none; }
  .answer :global(a:hover) { text-decoration: underline; }
  .answer :global(code) { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); }
  .answer :global(pre.code) { position: relative; margin: 0 0 8px; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--well); overflow: auto; tab-size: 4; }
  .answer :global(pre.code code) { padding: 0; background: none; font: 12.5px/20px var(--font-code); white-space: pre; }
  .answer :global(table) { display: block; max-width: 100%; overflow-x: auto; border-collapse: collapse; font-size: 13px; margin: 0 0 8px; }
  .answer :global(th), .answer :global(td) { padding: 6px 10px; text-align: left; vertical-align: top; overflow-wrap: normal; box-shadow: inset 0 -1px 0 var(--hair); }
  .answer :global(th) { color: var(--t3); font-weight: 500; font-size: 12px; }
  .answer :global(.copy) { position: absolute; top: 4px; right: 4px; height: 24px; padding: 0 8px; border-radius: 6px; background: var(--raised); color: var(--t2); font-size: 12px; opacity: 0; pointer-events: none; }
  .answer :global(pre.code:hover .copy), .answer :global(.copy:focus-visible) { opacity: 1; pointer-events: auto; }
  .answer :global(.copy:hover) { background: var(--fill); color: var(--t1); }

  .steps { display: flex; flex-direction: column; gap: 2px; }
  .step { display: flex; align-items: center; gap: 8px; height: 28px; font-size: 13px; color: var(--t2); border-radius: 6px; }
  .step.fold { cursor: pointer; color: var(--t3); }
  .step.fold:hover { color: var(--t2); }
  .thought { margin: 2px 0 6px 22px; color: var(--t2); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }

  .notice :global(a) { color: var(--acc-t); text-decoration: none; }
  .notice { display: flex; gap: 8px; font-size: 13px; line-height: 20px; color: var(--t2); user-select: text; }
  .notice :global(code) { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); }
  .notice :global(svg) { flex: none; margin-top: 2px; }
  .notice :global(.warn) { color: var(--warn); }
  .notice :global(.bad) { color: var(--bad); }
  .notice :global(.info) { color: var(--t3); }
</style>

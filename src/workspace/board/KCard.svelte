<script lang="ts">
  import { Bot, Check, FileText } from '@lucide/svelte'
  import { fsReadBytes } from '../../files/fs'
  import type { Card } from '../formats'
  import type { ChatMeta } from '../../chat/types'
  import { tagTone, view } from './model'

  let {
    card,
    chat,
    editing,
    resolve,
    ontoggle,
    onlink,
    oncommit,
    oncancel,
  }: {
    card: Card
    chat: ChatMeta | null
    editing: boolean
    resolve: (target: string) => string | null
    ontoggle: () => void
    onlink: (target: string) => void
    oncommit: (text: string) => void
    oncancel: () => void
  } = $props()

  const v = $derived(view(card))
  let area = $state<HTMLTextAreaElement>()
  let draft = $state('')
  let src = $state<string | null>(null)

  $effect(() => {
    if (!editing) return
    draft = card.text
    area?.focus()
    area?.select()
  })

  $effect(() => {
    const target = v.images[0]
    const path = target ? resolve(target) : null
    src = null
    if (!path) return
    let live = true
    const mime = /\.jpe?g$/i.test(path) ? 'jpeg' : /\.webp$/i.test(path) ? 'webp' : /\.gif$/i.test(path) ? 'gif' : 'png'
    void fsReadBytes(path).then(
      (b64) => live && (src = `data:image/${mime};base64,${b64}`),
      () => {},
    )
    return () => (live = false)
  })

  function key(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      oncommit(draft)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      oncancel()
    }
  }
</script>

<div class="kcard" class:done={card.done}>
  {#if editing}
    <textarea bind:this={area} bind:value={draft} rows="2" onkeydown={key} onblur={() => oncommit(draft)} aria-label="Card text"></textarea>
  {:else}
    {#if src}<img {src} alt="" draggable="false" />{/if}
    <div class="row">
      <button class="check" class:on={card.done} aria-label={card.done ? 'Mark not done' : 'Mark done'} aria-pressed={card.done} onpointerdown={(e) => e.stopPropagation()} onclick={ontoggle}>
        {#if card.done}<Check size={12} strokeWidth={2} />{/if}
      </button>
      <span class="title">{v.title || 'Untitled'}</span>
    </div>
    {#if v.tags.length || v.links.length || card.byAgent}
      <div class="meta">
        {#each v.tags as tag}<span class="tag {tagTone(tag)}">{tag}</span>{/each}
        {#each v.links as link}
          <button class="note" onpointerdown={(e) => e.stopPropagation()} onclick={() => onlink(link)}><FileText size={14} strokeWidth={1.5} />{link}</button>
        {/each}
        {#if card.byAgent}<span class="by"><Bot size={14} strokeWidth={1.5} />added by Claude</span>{/if}
      </div>
    {/if}
    {#if chat}
      <div class="meta"><span class="dot {chat.status}"></span>{chat.title}{#if chat.status === 'running' || chat.status === 'waiting'}{` · ${chat.status}`}{/if}</div>
    {/if}
  {/if}
</div>

<style>
  .kcard {
    background: var(--raised);
    border-radius: var(--r-ctl);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    box-shadow: inset 0 1px 0 rgb(255 255 255 / .04);
    cursor: default;
    user-select: none;
    position: relative;
  }
  img { width: 100%; max-height: 120px; object-fit: cover; border-radius: 6px; display: block; }
  .row { display: flex; align-items: flex-start; gap: 8px; }
  .title { color: var(--t1); flex: 1; padding-right: 20px; min-width: 0; overflow-wrap: anywhere; }
  .done .title { color: var(--t2); }
  .check {
    width: 16px;
    height: 16px;
    position: absolute;
    top: 10px;
    right: 10px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--t3);
    display: grid;
    place-items: center;
    color: var(--on-acc);
    opacity: 0;
    flex: none;
    transition: opacity var(--fast) var(--ease);
  }
  .check.on { background: var(--acc); box-shadow: none; opacity: 1; }
  .kcard:hover .check, .check:focus-visible { opacity: 1; }
  .meta { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 12px; color: var(--t3); }
  .tag { height: 20px; display: inline-flex; align-items: center; padding: 0 6px; border-radius: var(--r-key); font-size: 11px; background: var(--fill); color: var(--t2); }
  .tag.ui { background: rgb(47 95 216 / .18); color: var(--acc-t); }
  .tag.bug { background: rgb(229 72 77 / .16); color: #f28a8d; }
  .note {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--raised);
    color: var(--t1);
    font-size: 12px;
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .note:hover { background: var(--fill); }
  .by { display: inline-flex; align-items: center; gap: 4px; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--fill); flex: none; }
  .dot.running { background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  .dot.waiting { background: var(--warn); }
  .dot.error { background: var(--bad); }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
  textarea {
    width: 100%;
    resize: none;
    background: transparent;
    color: var(--t1);
    font: inherit;
    border: 0;
    outline: 0;
    padding: 0;
    user-select: text;
  }
</style>

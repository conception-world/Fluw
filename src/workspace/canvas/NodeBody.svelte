<script lang="ts">
  import { Box, File as FileIcon, FileText, Globe, Image as ImageIcon, SquareKanban } from '@lucide/svelte'
  import { chats } from '../../chat/state.svelte'
  import type { CanvasNode } from '../formats'
  import { renderMarkdown } from '../render/md'
  import { applyFolds, guardMd, handleMdClick, handleMdKey, type MdHandlers } from '../render/click'
  import '../render/md.css'
  import { readBoard, readImage, readNote } from './data'
  import { canvasHost } from './host.svelte'
  import { cardId, cardTitle, domain, placeOf, titleOf, type Kind } from './model'

  let {
    node,
    kind,
    refresh,
    oncheck,
    onopen,
    onurl,
  }: { node: CanvasNode; kind: Kind; refresh: number; oncheck: (line: number) => void; onopen: (target: string) => void; onurl: (url: string) => void } = $props()

  type Loaded = { src?: string; md?: string; card?: { title: string; column: string; chat: string | null } | null; failed?: boolean }

  let loaded = $state<Loaded>({})

  $effect(() => {
    void refresh
    const file = node.file ?? ''
    const id = cardId(node)
    let live = true
    const set = (v: Loaded) => live && (loaded = v)
    const fail = () => set({ failed: true })
    if (kind === 'image') readImage(file).then((src) => set({ src }), fail)
    else if (kind === 'note') readNote(file).then((md) => set({ md: md.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '').replace(/^\s*#[ \t][^\n]*\n+/, '') }), fail)
    else if (kind === 'card')
      readBoard(file).then((board) => {
        const column = board.columns.find((c) => c.cards.some((x) => x.id === id))
        const card = column?.cards.find((x) => x.id === id)
        set({ card: card && column ? { title: cardTitle(card.text), column: column.title, chat: card.chat } : null })
      }, fail)
    return () => (live = false)
  })

  const html = $derived(
    kind === 'text' || kind === 'sticky'
      ? renderMarkdown(node.text ?? '', canvasHost)
      : kind === 'note' && loaded.md !== undefined
        ? renderMarkdown(loaded.md, canvasHost, { readonly: true })
        : '',
  )
  const status = $derived(loaded.card?.chat ? (chats.list.find((c) => c.id === loaded.card!.chat)?.status ?? null) : null)
  const handlers: MdHandlers = {
    check: (line) => (kind === 'text' || kind === 'sticky') && oncheck(line),
    open: (target) => onopen(target),
    url: (u) => onurl(u),
    fold: (i, state) => (folds[i] = state),
  }

  let folds = $state<Record<number, string>>({})
  let root = $state<HTMLElement>()

  let foldText: string | undefined

  $effect(() => {
    void html
    if (foldText !== undefined && node.text !== foldText) folds = {}
    foldText = node.text
    if (root) applyFolds(root, folds)
  })

  function scroll(e: WheelEvent) {
    const el = e.currentTarget as HTMLElement
    if (!e.ctrlKey && !e.metaKey && el.scrollHeight > el.clientHeight) e.stopPropagation()
  }

  const STATUS_TEXT = { running: 'running', waiting: 'waiting for you', error: 'stopped with an error', idle: 'idle' }
</script>

{#snippet markdown()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="md" bind:this={root} onpointerdown={guardMd} ondblclick={guardMd} onwheel={scroll} onclick={(e) => handleMdClick(e, handlers)} onkeydown={(e) => handleMdKey(e, handlers)}>{@html html}</div>
{/snippet}

{#if kind === 'text'}
  {@render markdown()}
{:else if kind === 'sticky'}
  {@render markdown()}
{:else if kind === 'image'}
  <div class="nt"><ImageIcon size={12} strokeWidth={1.5} /><span class="cut">{placeOf(node.file ?? '')}</span></div>
  {#if loaded.src}<img src={loaded.src} alt={titleOf(node.file ?? '')} draggable="false" />{:else if loaded.failed}<p class="miss">Image not found</p>{/if}
{:else if kind === 'note'}
  <div class="nt"><FileText size={12} strokeWidth={1.5} />Note</div>
  <b>{titleOf(node.file ?? '')}</b>
  {#if loaded.failed}<p class="miss">Note not found</p>{:else}{@render markdown()}{/if}
{:else if kind === 'card'}
  <div class="nt"><SquareKanban size={12} strokeWidth={1.5} /><span class="cut">Card · {titleOf(node.file ?? '')}{loaded.card ? ` / ${loaded.card.column}` : ''}</span></div>
  {#if loaded.card}
    <b>{loaded.card.title}</b>
    {#if loaded.card.chat}
      <span class="status"><span class="dot {status ?? 'none'}"></span>{status ? STATUS_TEXT[status] : 'chat'}</span>
    {:else}
      <span class="status">No chat yet</span>
    {/if}
  {:else if loaded.card === null || loaded.failed}
    <p class="miss">Card not found</p>
  {/if}
{:else if kind === 'board'}
  <div class="nt"><SquareKanban size={12} strokeWidth={1.5} />Board</div>
  <b>{titleOf(node.file ?? '')}</b>
{:else if kind === 'link'}
  <div class="nt"><Globe size={12} strokeWidth={1.5} />Link</div>
  <b class="cut">{domain(node.url ?? '')}</b>
{:else if kind === 'unknown'}
  <div class="nt"><Box size={12} strokeWidth={1.5} /><span class="cut">{node.type}</span></div>
  <p class="miss">Kept as is in the file</p>
{:else if kind === 'file'}
  <div class="nt"><FileIcon size={12} strokeWidth={1.5} /><span class="cut">{placeOf(node.file ?? '')}</span></div>
  <b>{titleOf(node.file ?? '')}</b>
{/if}

<style>
  .nt { display: flex; align-items: center; gap: 6px; font-size: 11px; line-height: 16px; color: var(--t3); margin-bottom: 6px; min-width: 0; }
  .nt :global(svg) { flex: none; }
  .cut { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { display: block; color: var(--t1); font-weight: 500; margin-bottom: 4px; }
  b.cut { display: block; }
  .md { flex: 1 1 0; min-height: 0; overflow-y: auto; overflow-x: hidden; font-size: 12.5px; line-height: 19px; }
  .md::-webkit-scrollbar { width: 6px; }
  .md::-webkit-scrollbar-thumb { background: var(--fill); border-radius: 3px; }
  p { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .miss { color: var(--t3); }
  img { display: block; width: 100%; height: calc(100% - 22px); object-fit: contain; border-radius: 6px; }
  .status { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--t2); }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--t3); }
  .dot.running { background: var(--acc-t); }
  .dot.waiting { background: var(--warn); }
  .dot.error { background: var(--bad); }
</style>

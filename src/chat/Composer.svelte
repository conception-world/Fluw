<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { File as FileIcon, X } from '@lucide/svelte'
  import { convertFileSrc } from '@tauri-apps/api/core'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { open } from '@tauri-apps/plugin-dialog'
  import { toast } from '../ui/toast.svelte'
  import { inTauri } from '../lib/ipc'
  import { attach as attachStress, stressAttachments } from '../lib/stress'
  import { chats, currentMeta, draft, queueOf, queues, removeQueued, resume, send } from './state.svelte'
  import { attachmentAdd, chatRemote, chatSet, chatStop, chatWarm, projectFiles } from './ipc'
  import { applySuggestion, commandItems, nextMode, queuedLabel, warmGate, type SuggestItem } from './composer'
  import { mergeDraft } from './ask'
  import { filter, checkAttachment, mentionItems, trigger } from './suggest'
  import { auto, watchAuto } from '../agent/auto.svelte'
  import ComposerBar from './ComposerBar.svelte'
  import { queueTonight } from './night.svelte'
  import Suggest from './Suggest.svelte'
  import type { Attachment } from './types'

  let text = $state('')
  let caret = $state(0)
  let attachments = $state<Attachment[]>([])
  let input = $state<HTMLTextAreaElement>()
  let box = $state<HTMLDivElement>()
  let dragging = $state(false)
  let files = $state<string[]>([])
  let filesAsked = false
  let active = $state(0)
  let dismissed = $state(false)
  let moon = $state(false)
  let chain: Promise<void> = Promise.resolve()
  let shown: string | null = null
  const saved = new Map<string, { text: string; attachments: Attachment[] }>()
  const warmDue = warmGate(60_000)

  const meta = $derived(currentMeta())
  const queue = $derived(meta ? queues[meta.id] : null)
  const placeholder = $derived(`Message ${meta?.operator === 'codex' ? 'Codex' : 'Claude'}`)
  const running = $derived(meta?.status === 'running' || meta?.status === 'waiting')
  const trig = $derived(dismissed ? null : trigger(text, caret))
  const items = $derived.by<SuggestItem[]>(() => {
    if (!trig) return []
    if (trig.kind === '/') {
      return filter(commandItems(chats.commands), trig.query, (c) => c.name, (c) => c.description).slice(0, 50)
    }
    return mentionItems(auto.roles, files, trig.query)
  })
  const listOpen = $derived(items.length > 0)

  const fail = (e: unknown) => toast(String(e))

  $effect(() => {
    const id = chats.current
    untrack(() => {
      if (id === shown) return
      if (shown) saved.set(shown, { text, attachments })
      const d = (id && saved.get(id)) || { text: '', attachments: attachStress ? [...stressAttachments] : [] }
      text = d.text
      attachments = d.attachments
      caret = text.length
      moon = false
      shown = id
    })
  })

  $effect(() => {
    if (trig?.kind === '@' && !filesAsked) {
      filesAsked = true
      void projectFiles().then(
        (f) => (files = f),
        (e) => {
          filesAsked = false
          fail(e)
        },
      )
    }
  })

  $effect(() => {
    void trig?.query
    active = 0
  })

  $effect(() => {
    auto.draft = text
  })

  onMount(watchAuto)

  $effect(() => {
    if (!draft.text && !draft.attachments.length) return
    const merged = untrack(() => mergeDraft({ text, attachments }, draft, draft.mode))
    text = merged.text
    attachments = merged.attachments
    draft.text = ''
    draft.attachments = []
    draft.mode = 'replace'
    void tick().then(() => {
      input?.focus()
      input?.setSelectionRange(text.length, text.length)
      caret = text.length
    })
  })

  $effect(() => {
    void text
    if (!input) return
    input.style.height = 'auto'
    input.style.height = `${Math.min(input.scrollHeight, 240)}px`
  })

  function add(name: string, path?: string, data?: string, size = 0) {
    const id = chats.current
    if (!id) return
    chain = chain.then(async () => {
      const list = () => (id === chats.current ? attachments : (saved.get(id)?.attachments ?? []))
      const error = checkAttachment(name, size, list().length)
      if (error) return toast(error)
      try {
        const a = await attachmentAdd(id, name, path, data)
        if (list().some((x) => x.path === a.path)) return
        if (id === chats.current) attachments.push(a)
        else {
          const d = saved.get(id) ?? { text: '', attachments: [] }
          d.attachments.push(a)
          saved.set(id, d)
        }
      } catch (e) {
        fail(e)
      }
    })
  }

  const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p

  function addFile(file: File) {
    const reader = new FileReader()
    reader.onload = () => add(file.name || 'image.png', undefined, String(reader.result).split(',')[1] ?? '', file.size)
    reader.onerror = () => fail('Could not read the file')
    reader.readAsDataURL(file)
  }

  async function pick() {
    const chosen = await open({ multiple: true })
    if (!chosen) return
    for (const p of Array.isArray(chosen) ? chosen : [chosen]) add(baseName(p), p)
  }

  const attach = () => void pick().catch(fail)

  function paste(e: ClipboardEvent) {
    const list = [...(e.clipboardData?.files ?? [])]
    if (!list.length) return
    e.preventDefault()
    for (const f of list) addFile(new File([f], f.name || 'image.png', { type: f.type }))
  }

  function drop(e: DragEvent) {
    e.preventDefault()
    dragging = false
    const space = e.dataTransfer?.getData('text/x-fluw-space')
    if (space) return add(baseName(space), space)
    for (const f of e.dataTransfer?.files ?? []) addFile(f)
  }

  const over = (e: DragEvent) => {
    if (e.dataTransfer?.types.some((t) => t === 'Files' || t === 'text/x-fluw-space')) {
      e.preventDefault()
      dragging = true
    }
  }

  onMount(() => {
    if (!inTauri) return
    let off: (() => void) | undefined
    let gone = false
    const inside = (x: number, y: number) => {
      const r = box?.getBoundingClientRect()
      const k = window.devicePixelRatio
      return !!r && x / k >= r.left && x / k <= r.right && y / k >= r.top && y / k <= r.bottom
    }
    void getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload
        if (p.type === 'leave') dragging = false
        else if (p.type === 'drop') {
          const hit = inside(p.position.x, p.position.y)
          dragging = false
          if (hit) for (const path of p.paths) add(baseName(path), path)
        } else dragging = inside(p.position.x, p.position.y)
      })
      .then((fn) => (gone ? fn() : (off = fn)))
    return () => {
      gone = true
      off?.()
    }
  })

  function pickSuggestion(i: number) {
    const item = items[i]
    if (!item || !trig) return
    const r = applySuggestion(text, trig.from, caret, `${trig.kind}${item.name}`)
    text = r.text
    caret = r.caret
    void tick().then(() => {
      input?.focus()
      input?.setSelectionRange(r.caret, r.caret)
    })
  }

  async function submit() {
    const id = chats.current
    const body = text.trim()
    if (!id || (!body && !attachments.length)) return
    if (moon) {
      const kept = { text, attachments }
      text = ''
      caret = 0
      attachments = []
      moon = false
      await queueTonight(id, body, kept.attachments.map((a) => a.path)).catch((e) => {
        if (chats.current === id && !text) {
          text = kept.text
          attachments = kept.attachments
        }
        fail(e)
      })
      return
    }
    if (body === '/remote' && !attachments.length) {
      const kept = text
      text = ''
      caret = 0
      await chatRemote(id, !meta?.remoteUrl).catch((e) => {
        if (chats.current === id && !text) text = kept
        fail(e)
      })
      return
    }
    const sent = attachments
    text = ''
    caret = 0
    attachments = []
    dismissed = false
    await send(body, sent).catch(fail)
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) return
    const exact = trig?.kind === '/' && items.length === 1 && text.trim() === `/${items[0].name}`
    if (listOpen && !(exact && e.key === 'Enter')) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        active = (active + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length
      } else if (e.key === 'Enter' || e.key === 'Tab') pickSuggestion(active)
      else if (e.key === 'Escape') dismissed = true
      else return
      e.preventDefault()
      e.stopPropagation()
      return
    }
    if (e.key === 'Tab' && e.shiftKey && meta) {
      e.preventDefault()
      void chatSet(meta.id, 'mode', nextMode(meta.mode)).catch(fail)
    } else if (e.key === 'Enter' && !e.shiftKey && (text.trim() || attachments.length)) {
      e.preventDefault()
      void submit()
    }
  }

  function oninput() {
    dismissed = false
    caret = input?.selectionStart ?? text.length
    if (meta && !running && text.trim() && warmDue(meta.id)) void chatWarm(meta.id).catch(() => {})
  }

  const track = () => (caret = input?.selectionStart ?? 0)
  const thumb = (a: Attachment) => (inTauri ? convertFileSrc(a.path) : a.path)
  function stop() {
    if (!meta) return
    const q = queueOf(meta.id)
    if (q.items.length) q.paused = true
    void chatStop(meta.id).catch(fail)
  }
</script>

{#if meta}
  <div class="composer">
    {#if listOpen && trig}
      <Suggest {items} {active} kind={trig.kind} onpick={pickSuggestion} onhover={(i) => (active = i)} />
    {/if}
    {#if queue && (queue.items.length || queue.paused)}
      <div class="queue">
        {#each queue.items as q, i (i)}
          <div class="row">
            <span class="label">Queued · {queuedLabel(q.text, q.attachments.length)}</span>
            <button class="x" aria-label="Remove from queue" onclick={() => removeQueued(meta.id, i)}><X size={14} strokeWidth={1.5} /></button>
          </div>
        {/each}
        {#if queue.paused}
          <div class="row">
            <span class="label">Queue paused</span>
            <button class="resume" onclick={() => void resume(meta.id).catch(fail)}>Resume</button>
          </div>
        {/if}
      </div>
    {/if}
    <div class="box" class:drag={dragging} bind:this={box} role="group" aria-label="Message" ondragover={over} ondragleave={() => (dragging = false)} ondrop={drop}>
      {#if attachments.length}
        <div class="chips">
          {#each attachments as a, i (a.path)}
            <span class="chip">
              {#if a.image}<img src={thumb(a)} alt="" />{:else}<FileIcon size={16} strokeWidth={1.5} />{/if}
              <span class="name">{a.name}</span>
              <button class="x" aria-label="Remove {a.name}" onclick={() => attachments.splice(i, 1)}><X size={14} strokeWidth={1.5} /></button>
            </span>
          {/each}
        </div>
      {/if}
      <textarea
        data-composer
        aria-label={placeholder}
        bind:this={input}
        bind:value={text}
        {placeholder}
        rows="1"
        {onkeydown}
        {oninput}
        onkeyup={track}
        onclick={track}
        onpaste={paste}
      ></textarea>
      <ComposerBar {meta} {running} {moon} onattach={attach} onsend={() => void submit()} onstop={stop} onmoon={() => (moon = !moon)} />
    </div>
  </div>
{/if}

<style>
  .composer { position: relative; display: flex; flex-direction: column; }
  .box {
    border-radius: var(--r-box);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair);
    padding: 12px 8px 8px 16px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 0 1 auto;
    transition: box-shadow var(--fast) var(--ease);
  }
  .box:focus-within, .box.drag { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--acc-t) 45%, transparent); }
  textarea {
    width: 100%;
    min-height: 44px;
    max-height: 240px;
    flex: 1 1 auto;
    resize: none;
    border: 0;
    outline: none;
    background: none;
    color: var(--t1);
    font: 14px/22px var(--font-ui);
    padding: 0 8px 0 0;
    display: block;
  }
  textarea::placeholder { color: var(--t3); }
  .chips { display: flex; flex-wrap: wrap; align-content: flex-start; gap: 4px; margin-bottom: 8px; max-height: 60px; min-height: 0; overflow-y: auto; flex: 0 1 auto; }
  .chip {
    height: 28px;
    max-width: 220px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px 0 4px;
    border-radius: var(--r-ctl);
    background: var(--fill);
    color: var(--t2);
    font-size: 12px;
  }
  .chip img { width: 24px; height: 24px; border-radius: 4px; object-fit: cover; }
  .chip :global(svg) { margin-left: 4px; color: var(--t3); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { width: 20px; height: 20px; flex: none; display: grid; place-items: center; border-radius: 4px; color: var(--t3); }
  .x:hover { color: var(--t1); background: var(--fill-hover); }
  .queue { display: flex; flex-direction: column; gap: 4px; padding: 0 8px 8px; max-height: 96px; min-height: 0; overflow-y: auto; flex: 0 1 auto; }
  .row { display: flex; align-items: center; gap: 8px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .row .label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .resume { color: var(--acc-t); font-size: 12px; }
  .resume:hover { color: var(--t1); }
</style>

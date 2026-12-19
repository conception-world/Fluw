<script lang="ts">
  import { onMount } from 'svelte'
  import { Editor } from '@tiptap/core'
  import { EditorState } from '@tiptap/pm/state'
  import type { SuggestionProps } from '@tiptap/suggestion'
  import { Book, Image as ImageIcon, PanelRight } from '@lucide/svelte'
  import { baseName, underRoot } from '../editor/tabs'
  import DiskBar from '../editor/DiskBar.svelte'
  import { isNotFound, openFile } from '../editor/editors.svelte'
  import { fsListDir, fsReadBytes, fsReadText, fsWriteBytes, fsWriteText, onFsChanged } from '../files/fs'
  import { project } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import { access, writeFailure } from '../lib/access.svelte'
  import { arrive, leave, restoreStep, type Kept } from './unsaved.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { openUrl } from '../chat/ipc'
  import type { RenderHost } from './render/md'
  import './render/md.css'
  import NoteSide, { noteSide, toggleNoteSide } from './note/NoteSide.svelte'
  import { noteReveal } from './note/reveal.svelte'
  import { searchVault } from './space.svelte'
  import { spaceList, spaceNewAt } from './ipc'
  import type { Tool } from './types'
  import { noteExtensions, isImagePath, isNoteTarget, markMissing, reloadImages, type NoteHost } from './note/schema'
  import { blockAt, fromDoc, joinNote, outline, readProps, section, splitNote, toDoc, writeProp, type Heading, type Note, type Prop } from './note/markdown'
  import { imageExt, linkText, locate, nextAttachment, placeOf, resolveLink } from './note/links'
  import { beforeWrite, onDisk } from './note/sync'
  import { Slash, WikiSuggest, blocks, linkQuery, type LinkPick, type SuggestView } from './note/slash'
  import { vaultIndex, watchVaultIndex } from './note/index.svelte'
  import { fuzzy, parts } from '../palette/fuzzy'
  import { place, type MenuItem } from '../lib/menu'
  import { openView } from './views'

  let { path }: { path: string } = $props()

  let noteWidth = $state(0)
  let overlay = $state(false)
  const narrow = $derived(noteWidth > 0 && noteWidth < 640)
  const sideShown = $derived(narrow ? overlay : noteSide.open)
  const togglePanel = () => (narrow ? (overlay = !overlay) : toggleNoteSide())
  const rel = $derived(underRoot(path, project ?? '') ?? path)
  const at = $derived(placeOf(rel))
  const tool = $derived(at.tool.split('/')[1]?.toLowerCase() as Tool)
  const title = $derived(baseName(path).replace(/\.md$/i, ''))
  const crumbs = $derived(rel.replace(/^Workspace\//, '').replace(/\.md$/i, '').split('/').join(' / '))

  let host: HTMLDivElement
  let scroller: HTMLDivElement
  let picker: HTMLInputElement
  let editor: Editor | null = null
  let fields = $state<Prop[]>([])
  let conflict = $state(false)
  let heads = $state<Heading[]>([])
  let active = $state(-1)
  let headMenu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)
  let loaded = false
  type PopItem = { label: string; hit?: number[]; folder?: string; image?: boolean }
  let pop = $state<{ items: PopItem[]; active: number; x: number; y: number; w: number; label: string; links: boolean; pick: (i: number) => void } | null>(null)

  let note: Note = { front: '', body: '', eol: '\n' }
  let saved = ''
  let written: string | null = null
  let edits = 0
  let savedEdits = 0
  let saving = false
  let failed = false
  let bodyEdited = false
  let inflight: Promise<void> = Promise.resolve()
  let attaching: Promise<void> = Promise.resolve()
  const reserved = new Set<string>()
  let timer: ReturnType<typeof setTimeout> | undefined
  const images = new Map<string, Promise<string | null>>()

  const fail = (e: unknown) => toast(String(e))
  const dirty = () => edits !== savedEdits
  const buffer = () => joinNote(note, bodyEdited && editor ? fromDoc(editor.getJSON()) : null)

  const mime = (p: string) => {
    const ext = p.slice(p.lastIndexOf('.') + 1).toLowerCase()
    return ext === 'svg' ? 'image/svg+xml' : ext === 'jpg' ? 'image/jpeg' : `image/${ext}`
  }

  const find = (target: string, read: (p: string) => Promise<unknown>) =>
    locate(target, at, read, () => spaceList(tool).then((l) => l.filter((i) => !i.dir).map((i) => i.path)), inVault && vaultIndex.ready ? { from: spaceRel, files: vaultIndex.files } : undefined)

  const image = (target: string) => {
    if (!images.has(target))
      images.set(
        target,
        find(target, fsReadBytes)
          .then((p) => (p ? fsReadBytes(p).then((b64) => `data:${mime(p)};base64,${b64}`) : null))
          .catch(() => null)
          .then((url) => {
            if (!url) images.delete(target)
            return url
          }),
      )
    return images.get(target)!
  }

  const inVault = $derived(tool === 'vault')
  const spaceRel = $derived(rel.replace(/^Workspace\//, ''))
  const missing = (target: string) => inVault && vaultIndex.ready && !resolveLink(target, spaceRel, vaultIndex.files)

  const watchers = new Set<() => void>()
  const refresh = () => watchers.forEach((f) => f())
  const ready = new Map<string, string>()

  const render: RenderHost = {
    exists: (t) => !missing(t),
    image(t) {
      const url = ready.get(t)
      if (url) return url
      void image(t).then((u) => {
        if (!u || ready.has(t)) return
        ready.set(t, u)
        refresh()
      })
      return null
    },
  }

  async function read(target: string, heading: string) {
    if (missing(target)) return null
    const file = await find(target, fsReadText)
    if (!file) return null
    const body = splitNote(await fsReadText(file)).body
    return section(body, heading) ?? body
  }

  const links: NoteHost = {
    image,
    open: (t) => void open(t).catch(fail),
    missing,
    render,
    read,
    url: (u) => void openUrl(u).catch(fail),
    tag: (t) => searchVault(`#${t}`),
    watch: (fn) => {
      watchers.add(fn)
      return () => void watchers.delete(fn)
    },
  }

  const shownFile = (p: string) => p.slice(p.lastIndexOf('/') + 1).replace(/\.md$/i, '')

  const isNote = (p: string) => Number(/\.md$/i.test(p))

  function linkItems(query: string): LinkPick[] {
    if (!inVault) return []
    const { name, alias } = linkQuery(query)
    return vaultIndex.files
      .flatMap((item) => {
        const m = fuzzy(name.trim(), shownFile(item))
        return m ? [{ item, ...m }] : []
      })
      .sort((a, b) => b.score - a.score || isNote(b.item) - isNote(a.item) || a.item.length - b.item.length)
      .slice(0, 20)
      .map(({ item, indices }) => {
        const folder = item.split('/').slice(1, -1).join(' / ')
        return { label: shownFile(item), path: item, hit: indices, folder: folder || 'Vault', image: isImagePath(item), alias }
      })
  }

  function refreshImages() {
    images.clear()
    ready.clear()
    if (host) reloadImages(host, links)
    refresh()
  }

  async function open(target: string) {
    if (!target.trim()) return
    const note = isNoteTarget(target)
    const file = await find(target, note ? fsReadText : fsReadBytes)
    if (file) return void (await openFile(file).catch(fail))
    if (!note) return toast(`${target} was not found`)
    await openFile(`Workspace/${await spaceNewAt(`${at.tool.replace(/^Workspace\//, '')}/${target.replace(/\.md$/i, '')}`)}`)
  }

  function headings() {
    if (!editor) return
    heads = outline(editor.state.doc)
    spot()
  }

  const blockDom = (pos: number) => editor?.view.nodeDOM(pos) as HTMLElement | null | undefined

  function spot() {
    if (!scroller || !heads.length) return void (active = -1)
    const top = scroller.getBoundingClientRect().top + 48
    active = Math.max(0, heads.filter((h) => (blockDom(h.pos)?.getBoundingClientRect().top ?? Infinity) <= top).length - 1)
  }

  const jump = (i: number) => blockDom(heads[i]?.pos ?? -1)?.scrollIntoView({ block: 'start', behavior: 'smooth' })

  const count = (s: string) => s.split('\n').length - 1

  function reveal() {
    if (!editor || !loaded || !noteReveal.path || noteReveal.path !== rel.toLowerCase()) return
    const line = noteReveal.line - 1 - count(note.front) - count(/^(?:\r?\n)*/.exec(note.body)![0])
    noteReveal.path = ''
    const i = blockAt(editor.getJSON(), line)
    let pos = 0
    editor.state.doc.forEach((_, offset, at) => at === i && (pos = offset))
    blockDom(pos)?.scrollIntoView({ block: 'center' })
  }

  function headContext(e: MouseEvent) {
    e.preventDefault()
    headMenu = { x: e.clientX, y: e.clientY, items: [{ label: sideShown ? 'Hide note panel' : 'Show note panel', run: togglePanel }] }
  }

  const view = <T extends PopItem>(label: string, w: number, rich = false): SuggestView<T> => ({
    show: (p: SuggestionProps<T, T>) => {
      const r = p.clientRect?.()
      if (!r || !p.items.length) return void (pop = null)
      const pos = place(r.left, r.bottom + 4, w, Math.min(p.items.length, 11) * 32 + 8, innerWidth, innerHeight, 8, 'start', r.height + 8)
      pop = { items: p.items, active: Math.min(pop?.active ?? 0, p.items.length - 1), ...pos, w, label, links: rich, pick: (i) => p.command(p.items[i]) }
    },
    hide: () => (pop = null),
    key,
  })

  function key(e: KeyboardEvent) {
    if (!pop) return false
    const n = pop.items.length
    if (e.key === 'ArrowDown') pop.active = (pop.active + 1) % n
    else if (e.key === 'ArrowUp') pop.active = (pop.active - 1 + n) % n
    else if (e.key === 'Enter') pop.pick(pop.active)
    else if (e.key === 'Escape') pop = null
    else return false
    return true
  }

  function schedule() {
    clearTimeout(timer)
    timer = setTimeout(() => void save(), 600)
  }

  function edited() {
    edits++
    failed = false
    schedule()
  }

  function bodyChanged() {
    bodyEdited = true
    edited()
    headings()
  }

  function apply(text: string) {
    note = splitNote(text)
    saved = text
    written = null
    savedEdits = edits
    conflict = false
    bodyEdited = false
    images.clear()
    fields = readProps(note.front)
    if (!editor) return
    editor.commands.setContent(toDoc(note.body), { emitUpdate: false })
    const s = editor.state
    editor.view.updateState(EditorState.create({ doc: s.doc, plugins: s.plugins }))
    loaded = true
    headings()
    reveal()
  }

  async function write(text: string, mark: number, closing = false) {
    saving = true
    try {
      const disk = await fsReadText(path).catch((e) => (isNotFound(e) ? null : Promise.reject(e)))
      const step = beforeWrite({ disk, saved, text, closing })
      if (step === 'gone') return void toast(`${title} no longer exists. Your edits are kept, so use Save as… to save them`)
      if (step === 'conflict') {
        if (closing) toast(`${title} changed on disk. Open it again to choose which version to keep`)
        else conflict = true
        return
      }
      if (step === 'write') {
        written = text
        await fsWriteText(path, text)
      }
      saved = text
      savedEdits = mark
    } catch (e) {
      written = null
      failed = true
      toast(await writeFailure(e))
    } finally {
      saving = false
    }
  }

  function save() {
    clearTimeout(timer)
    if (!dirty() || conflict || !editor) return inflight
    const text = buffer()
    const mark = edits
    inflight = inflight.then(() => write(text, mark)).then(() => {
      if (dirty() && !conflict && !failed && editor) schedule()
    })
    return inflight
  }

  async function check() {
    let disk: string | null
    try {
      disk = await fsReadText(path)
    } catch (e) {
      if (!isNotFound(e)) fail(e)
      return
    }
    const step = onDisk({ disk, saved, written, buffer: buffer(), busy: dirty() || saving })
    if (step === 'reload') apply(disk)
    else if (step === 'conflict') conflict = true
    else if (step === 'adopt') {
      saved = disk
      savedEdits = edits
    }
  }

  async function reload() {
    try {
      apply(await fsReadText(path))
    } catch (e) {
      fail(e)
    }
  }

  async function keep() {
    try {
      saved = await fsReadText(path)
    } catch (e) {
      if (!isNotFound(e)) return fail(e)
    }
    conflict = false
    edits++
    failed = false
    void save()
  }

  function restore(k: Kept) {
    const step = restoreStep(k, saved)
    if (step === 'clean') return
    const disk = saved
    apply(k.text)
    saved = step === 'conflict' ? k.base : disk
    conflict = step === 'conflict'
    edits++
    if (step === 'restore' && !access.readOnly) schedule()
  }

  function setProp(key: string, value: string) {
    if (access.readOnly) return
    note = { ...note, front: writeProp(note.front, key, value) }
    edited()
  }

  async function attach(file: Blob) {
    const b64 = await new Promise<string>((ok, bad) => {
      const r = new FileReader()
      r.onload = () => ok(String(r.result).slice(String(r.result).indexOf(',') + 1))
      r.onerror = () => bad(r.error)
      r.readAsDataURL(file)
    })
    const dir = `${at.tool}/attachments`
    const taken = await fsListDir(dir).then((l) => l.map((e) => e.name), () => [])
    const name = nextAttachment(baseName(path), [...taken, ...reserved], imageExt(file.type))
    reserved.add(name)
    await fsWriteBytes(`${dir}/${name}`, b64)
    images.set(name, Promise.resolve(`data:${file.type || 'image/png'};base64,${b64}`))
    editor?.chain().focus().insertContent({ type: 'wikilink', attrs: { raw: `![[${name}]]` } }).run()
  }

  function queueAttach(file: Blob) {
    attaching = attaching.then(() => attach(file)).catch(fail)
  }

  function picked() {
    const file = picker.files?.[0]
    picker.value = ''
    if (file) queueAttach(file)
  }

  function keydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
      e.preventDefault()
      void save()
    }
  }

  $effect(() => {
    void vaultIndex.files
    if (!host) return
    markMissing(host, links)
    reloadImages(host, links, true)
    refresh()
  })

  $effect(() => {
    void noteReveal.nonce
    reveal()
  })

  $effect(() => {
    editor?.setEditable(!access.readOnly)
  })

  onMount(() => {
    watchVaultIndex()
    const all = blocks(() => picker.click())
    editor = new Editor({
      element: host,
      editable: !access.readOnly,
      extensions: [
        ...noteExtensions(links),
        Slash(() => all, view('Blocks', 220)),
        WikiSuggest(linkItems, (pick) => linkText(pick.path, vaultIndex.files), view<LinkPick>('Links', 300, true)),
      ],
      editorProps: {
        handlePaste: (_view, e) => {
          const file = [...(e.clipboardData?.files ?? [])].find((f) => f.type.startsWith('image/'))
          if (!file) return false
          queueAttach(file)
          return true
        },
      },
      onUpdate: bodyChanged,
    })
    let alive = true
    let depart = () => {}
    void fsReadText(path).then((disk) => {
      if (!alive) return
      apply(disk)
      depart = arrive(path, { clean: () => !dirty() && !saving && !conflict, adopt: restore })
    }, fail)
    const off = onFsChanged((paths) => {
      if (!paths.length || paths.some(isImagePath)) refreshImages()
      else if (paths.some((p) => /\.md$/i.test(p) && p.toLowerCase() !== rel.toLowerCase())) refresh()
      if (!paths.length || paths.some((p) => p.toLowerCase() === rel.toLowerCase())) void check()
    })
    const close = openView(path, { kind: 'note', dirty, flush: save, text: buffer })
    return () => {
      alive = false
      close()
      depart()
      void off.then((f) => f())
      clearTimeout(timer)
      const text = dirty() ? buffer() : ''
      const mark = edits
      void leave(path, 'note', { dirty, text, base: saved, attempt: () => (conflict ? Promise.resolve() : inflight.then(() => write(text, mark, true))) })
      editor?.destroy()
      editor = null
    }
  })
</script>

<div class="note" role="presentation" bind:clientWidth={noteWidth} onkeydown={keydown}>
  {#if conflict}<DiskBar onreload={() => void reload()} onkeep={() => void keep()} />{/if}
  <div class="head" role="presentation" oncontextmenu={headContext}>
    <span class="crumbs">{crumbs}</span>
    <IconButton icon={PanelRight} label={sideShown ? 'Hide note panel' : 'Show note panel'} pressed={sideShown} size={28} onclick={togglePanel} />
  </div>
  <div class="main">
  <div class="scroll" role="presentation" bind:this={scroller} onscroll={spot} onpointerdown={() => (overlay = false)}>
    <div class="page">
      <h1>{title}</h1>
      {#if fields.length}
        <div class="props">
          {#each fields as p (p.key)}
            <span class="key">{p.key}</span>
            <input value={p.value} aria-label={p.key} spellcheck="false" oninput={(e) => setProp(p.key, e.currentTarget.value)} />
          {/each}
        </div>
      {/if}
      <div class="body" bind:this={host}></div>
    </div>
  </div>
  {#if sideShown}<div class="side-slot" class:over={narrow}><NoteSide path={spaceRel} {tool} {heads} {active} onjump={jump} onlink={(t) => links.open(t)} /></div>{/if}
  </div>
  <input class="file" type="file" accept="image/*" bind:this={picker} onchange={() => void picked()} />
</div>

{#if headMenu}
  <Menu items={headMenu.items} x={headMenu.x} y={headMenu.y} label="Note" onclose={() => (headMenu = null)} />
{/if}

{#if pop}
  <div class="menu" role="listbox" aria-label={pop.label} style:left="{pop.x}px" style:top="{pop.y}px" style:width="{pop.w}px">
    {#each pop.items as b, i (i)}
      <button role="option" aria-selected={i === pop.active} class:active={i === pop.active} onpointerenter={() => pop && (pop.active = i)} onmousedown={(e) => { e.preventDefault(); pop?.pick(i) }}>
        {#if pop.links}
          {@const Icon = b.image ? ImageIcon : Book}
          <Icon size={14} strokeWidth={1.5} />
          <span class="label">{#each parts(b.label, b.hit ?? []) as p}<b class:hit={p.on}>{p.text}</b>{/each}</span>
          <span class="where">{b.folder}</span>
        {:else}{b.label}{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .note { position: absolute; inset: 0; container-type: inline-size; display: flex; flex-direction: column; background: var(--well); }
  .head { flex: none; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 8px 0 16px; color: var(--t3); font-size: 12px; }
  .crumbs { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .main { position: relative; flex: 1; min-height: 0; display: flex; }
  .side-slot { flex: none; display: flex; min-height: 0; }
  .side-slot.over { position: absolute; top: 0; right: 0; bottom: 0; z-index: 5; max-width: calc(100% - 24px); box-shadow: 0 8px 24px rgb(0 0 0 / .4); }
  .scroll { flex: 1; min-width: 0; overflow: auto; }
  .page { max-width: 640px; margin: 0 auto; padding: 8px 24px 32px; font: 14px/22px var(--font-ui); color: var(--t2); }
  h1 { margin: 0 0 4px; font: 600 24px/32px var(--font-ui); color: var(--t1); }
  .props { display: grid; grid-template-columns: 96px 1fr; row-gap: 4px; margin: 8px 0 20px; font-size: 12px; line-height: 20px; }
  .key { color: var(--t3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @container (max-width: 359px) { .props { grid-template-columns: minmax(0, 1fr); } .props input { margin-left: 0; } }
  .props input { min-width: 0; height: 20px; padding: 0 4px; margin-left: -4px; border: 0; border-radius: var(--r-key); background: none; color: var(--t1); font: inherit; outline: none; }
  .props input:hover { background: var(--raised); }
  .props input:focus { background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); }
  .file { display: none; }

  .body :global(.ProseMirror) { outline: none; min-height: 120px; user-select: text; overflow-wrap: anywhere; }
  .body :global(.ProseMirror > :first-child) { margin-top: 0; }
  .body :global(p) { margin: 0 0 12px; }
  .body :global(h1), .body :global(h2), .body :global(h3) { color: var(--t1); }
  .body :global(h1) { margin: 24px 0 8px; font: 600 20px/28px var(--font-ui); }
  .body :global(h2) { margin: 24px 0 8px; font: 600 17px/24px var(--font-ui); }
  .body :global(h3) { margin: 24px 0 8px; font: 500 15px/22px var(--font-ui); }
  .body :global(strong) { color: var(--t1); font-weight: 600; }
  .body :global(a), .body :global(.wl) { color: var(--acc-t); text-decoration: none; cursor: pointer; }
  .body :global(.wl.missing) { color: var(--t3); text-decoration: underline dotted; text-underline-offset: 3px; }
  .body :global(a:hover) { text-decoration: underline; }
  .body :global(ul), .body :global(ol) { margin: 0 0 12px; padding-left: 24px; }
  .body :global(li > p) { margin: 0; }
  .body :global(ul[data-type='taskList']) { padding-left: 0; list-style: none; }
  .body :global(ul[data-type='taskList'] ul[data-type='taskList']) { padding-left: 24px; }
  .body :global(ul[data-type='taskList'] > li) { display: flex; align-items: flex-start; gap: 10px; margin: 6px 0; }
  .body :global(ul[data-type='taskList'] > li > label) { flex: none; display: flex; height: 22px; align-items: center; }
  .body :global(ul[data-type='taskList'] > li > div) { flex: 1; min-width: 0; }
  .body :global(ul[data-type='taskList'] > li > div > p) { margin: 0; }
  .body :global(ul[data-type='taskList'] > li[data-checked='true'] > div > p) { color: var(--t3); text-decoration: line-through; }
  .body :global(input[type='checkbox']) { appearance: none; width: 14px; height: 14px; margin: 0; border-radius: var(--r-key); box-shadow: inset 0 0 0 1.5px var(--t3); cursor: pointer; display: grid; place-items: center; }
  .body :global(input[type='checkbox']:checked) { background: var(--acc); box-shadow: none; }
  .body :global(input[type='checkbox']:checked::after) { content: ''; width: 7px; height: 4px; margin-top: -2px; border: solid var(--on-acc); border-width: 0 0 2px 2px; transform: rotate(-45deg); }
  .body :global(blockquote) { margin: 0 0 12px; padding-left: 12px; box-shadow: inset 2px 0 0 var(--hair); }
  .body :global(code) { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); }
  .body :global(pre) { margin: 0 0 12px; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--surface); overflow: auto; tab-size: 4; }
  .body :global(pre code) { padding: 0; background: none; font: 12.5px/20px var(--font-code); white-space: pre; }
  .body :global(pre.raw) { margin: 0 0 12px; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--surface); color: var(--t3); font: 12.5px/20px var(--font-code); white-space: pre-wrap; }
  .body :global(hr) { margin: 16px 0; border: 0; height: 1px; background: var(--hair); }
  .body :global(img.embed) { display: block; max-width: 100%; border-radius: 10px; margin: 0 0 12px; }
  .body :global(img.embed.missing) { min-height: 64px; background: var(--raised); }
  .body :global(img.ProseMirror-selectednode) { box-shadow: 0 0 0 2px var(--acc); }
  .body :global(table) { width: 100%; margin: 0 0 12px; border-collapse: collapse; font-size: 13px; table-layout: fixed; }
  .body :global(th), .body :global(td) { padding: 6px 10px; text-align: left; vertical-align: top; box-shadow: inset 0 -1px 0 var(--hair); }
  .body :global(th) { color: var(--t3); font-weight: 500; font-size: 12px; }
  .body :global(td > p), .body :global(th > p) { margin: 0; }
  .body :global(.selectedCell) { background: color-mix(in srgb, var(--acc) 18%, transparent); }
  .body :global([data-tag]) { display: inline-flex; align-items: center; height: 20px; padding: 0 6px; border-radius: var(--r-key); background: color-mix(in srgb, var(--acc) 14%, transparent); color: var(--acc-t); font-size: 12px; line-height: 20px; vertical-align: 1px; cursor: pointer; }
  .body :global(.callout-view) { margin: 0 0 14px; }
  .body :global(.callout-view .callout) { margin: 0; padding: 10px 12px; background: var(--raised); cursor: text; }
  .body :global(.callout-view .callout-title) { margin-bottom: 4px; }
  .body :global(.callout-view .callout[data-type='note'] .callout-icon), .body :global(.callout-view .callout[data-type='info'] .callout-icon) { color: var(--acc-t); }
  .body :global(.callout-view .md) { font-size: 14px; line-height: 22px; }
  .body :global(.callout-src) { display: block; width: 100%; min-height: 44px; field-sizing: content; padding: 10px 12px; border: 0; border-radius: var(--r-ctl); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); color: var(--t1); font: 12.5px/20px var(--font-code); resize: none; outline: none; }
  .body :global(.note-embed) { display: block; margin: 0; padding: 10px 12px; border-radius: var(--r-ctl); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hair); white-space: normal; cursor: default; }
  .body :global(.note-embed .eh) { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; font-size: 12px; line-height: 16px; color: var(--t3); }
  .body :global(.note-embed .eh svg) { flex: none; width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
  .body :global(.note-embed .eh a) { color: var(--acc-t); font-weight: 500; cursor: pointer; }
  .body :global(.note-embed .eh a:hover) { text-decoration: underline; }
  .body :global(.note-embed .eh small) { margin-left: auto; font-size: 11px; }
  .body :global(.note-embed.missing .eh a) { color: var(--t3); text-decoration: underline dotted; text-underline-offset: 3px; }
  .body :global(.note-embed .md) { max-height: 320px; overflow-y: auto; font-size: 13px; line-height: 20px; }
  .body :global(.note-embed .md:empty) { display: none; }
  .body :global(.note-embed .md > :last-child), .body :global(.callout-body > :last-child) { margin-bottom: 0; }
  .body :global(p > .note-embed ~ .ProseMirror-separator), .body :global(p > .note-embed ~ .ProseMirror-trailingBreak) { display: none; }
  .body :global(p.is-empty[data-placeholder]::before) { content: attr(data-placeholder); float: left; display: flex; align-items: center; height: 22px; padding: 0 10px; border-radius: 6px; background: var(--raised); color: var(--t3); font-size: 12px; pointer-events: none; }

  .menu { position: fixed; z-index: 50; width: 220px; padding: 4px; border-radius: var(--r-card); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4); animation: menu-in var(--menu) var(--ease); }
  @keyframes menu-in { from { opacity: 0; transform: translateY(-4px); } }
  .menu button { width: 100%; height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-radius: var(--r-ctl); color: var(--t1); text-align: left; font: 13px var(--font-ui); white-space: nowrap; }
  .menu button.active { background: var(--fill); }
  .menu button > :global(svg) { flex: none; color: var(--t3); }
  .menu .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--t2); }
  .menu .label b { font-weight: 400; }
  .menu .label b.hit { color: var(--t1); font-weight: 600; }
  .menu button.active .label { color: var(--t1); }
  .menu .where { flex: none; margin-left: auto; padding-left: 16px; font-size: 11px; color: var(--t3); }
</style>

<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { FileText, Image as ImageIcon, Link, MousePointer2, SquareDashed, SquareKanban, StickyNote, Type } from '@lucide/svelte'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { open } from '@tauri-apps/plugin-dialog'
  import Menu from '../ui/Menu.svelte'
  import { tip } from '../ui/tip'
  import { toast } from '../ui/toast.svelte'
  import { access, writeFailure } from '../lib/access.svelte'
  import { arrive, leave, restoreStep, type Kept } from './unsaved.svelte'
  import DiskBar from '../editor/DiskBar.svelte'
  import type { MenuItem } from '../lib/menu'
  import { inTauri, project } from '../lib/ipc'
  import { ask } from '../chat/state.svelte'
  import { openPath, openUrl } from '../chat/ipc'
  import { openFile } from '../editor/editors.svelte'
  import { baseName, underRoot } from '../editor/tabs'
  import { absolutePath } from '../files/fs'
  import { onSpaceChanged } from './ipc'
  import { GONE, saveMerged, type Canvas, type CanvasEdge, type CanvasNode } from './formats'
  import { openView } from './views'
  import NodeBody from './canvas/NodeBody.svelte'
  import { mdAction } from './render/click'
  import { loadTargets, resolveTarget } from './canvas/host.svelte'
  import { attachImage, listAttachedImages, listFiles, readBoard, readCanvas, readImage, writeCanvas } from './canvas/data'
  import { History } from './canvas/history'
  import { afterRead, canReload } from './canvas/sync'
  import { merge } from './canvas/merge'
  import { IMAGE, SIZES, STICKY, cardTitle, fileNode, kindOf, newId, removeNodes, snapEdges, stable, titleOf, toggleNodeTask } from './canvas/model'
  import {
    anchor,
    arrowPath,
    contains,
    edgePath,
    inside,
    midpoint,
    rectFrom,
    resize,
    sides,
    toWorld,
    zoomAt,
    MIN_SIZE,
    type Box,
    type Corner,
    type Point,
    type Side,
    type View,
  } from './canvas/geometry'

  let { path }: { path: string } = $props()

  type Tool = 'select' | 'text' | 'sticky' | 'image' | 'note' | 'card' | 'edge' | 'group'
  type Drag =
    | { kind: 'pan'; start: Point; view: View }
    | { kind: 'move'; start: Point; origin: Record<string, Point>; before: string }
    | { kind: 'resize'; id: string; corner: Corner; start: Point; box: Box; before: string }
    | { kind: 'edge'; from: string; to: Point }
    | { kind: 'group'; start: Point; to: Point }

  const TOOLS: { id: Tool; icon: typeof Type; label: string }[] = [
    { id: 'select', icon: MousePointer2, label: 'Select' },
    { id: 'text', icon: Type, label: 'Text' },
    { id: 'sticky', icon: StickyNote, label: 'Post-it' },
    { id: 'image', icon: ImageIcon, label: 'Image' },
    { id: 'note', icon: FileText, label: 'Note' },
    { id: 'card', icon: SquareKanban, label: 'Kanban card' },
    { id: 'edge', icon: Link, label: 'Connection' },
    { id: 'group', icon: SquareDashed, label: 'Group' },
  ]
  const PICKERS: Tool[] = ['image', 'note', 'card']
  const CORNERS: Corner[] = ['nw', 'ne', 'sw', 'se']
  const TINT: Record<string, string> = { '1': '#e5484d', '2': '#e8833a', '3': '#d9a440', '4': '#4cc38a', '5': '#3fb6c6', '6': '#9b7be0' }
  const SAVE_MS = 300
  const DROP_TYPES = ['text/x-fluw-space', 'text/x-fluw-path', 'text/uri-list']

  let canvas = $state<Canvas>({ nodes: [], edges: [] })
  let view = $state<View>({ x: 40, y: 56, scale: 1 })
  let tool = $state<Tool>('select')
  let selected = $state<string[]>([])
  let edgeSel = $state<string | null>(null)
  let editing = $state<string | null>(null)
  let labeling = $state<string | null>(null)
  let spaceHeld = $state(false)
  let drag = $state<Drag | null>(null)
  let menu = $state<{ x: number; y: number; items: MenuItem[]; label: string } | null>(null)
  let refresh = $state(0)
  let el = $state<HTMLDivElement>()

  const history = new History<string>(50)
  let editBefore = ''
  let timer: ReturnType<typeof setTimeout> | null = null
  let writing = false
  let stale = false
  let conflict = $state(false)
  let depart = () => {}
  let alive = true
  let saving: Promise<void> = Promise.resolve()
  let saved = ''
  let base: Canvas = { nodes: [], edges: [] }

  const fail = (e: unknown) => toast(String(e))
  const snap = () => JSON.stringify(canvas)
  const byId = $derived(new Map(canvas.nodes.map((n) => [n.id, n])))
  const groups = $derived(canvas.nodes.filter((n) => n.type === 'group'))
  const others = $derived(canvas.nodes.filter((n) => n.type !== 'group'))
  const single = $derived(selected.length === 1 ? selected[0] : null)
  const unsavedCanvas = () => !!saved && stable($state.snapshot(canvas) as Canvas) !== saved
  const sync = () => ({ busy: !!drag || !!editing || !!labeling, pending: !!timer || unsavedCanvas(), writing, saved })

  function schedule() {
    if (access.readOnly || conflict) return
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => void save(), SAVE_MS)
  }

  function adopt(c: Canvas) {
    base = structuredClone(c)
    saved = stable(c)
  }

  function save() {
    if (timer) clearTimeout(timer)
    timer = null
    saving = saving.then(write)
    return saving
  }

  async function write() {
    writing = true
    const wasStale = stale
    stale = false
    const io = {
      local: () => $state.snapshot(canvas) as Canvas,
      read: () => readCanvas(path),
      same: (a: Canvas, b: Canvas) => stable(a) === stable(b),
      merge,
      adopt: (merged: Canvas) => {
        canvas = merged
        history.clear()
        selected = selected.filter((id) => merged.nodes.some((n) => n.id === id))
      },
      write: (body: Canvas, at: Canvas) => writeCanvas(path, body, at).then(() => body),
    }
    try {
      adopt((await saveMerged(io, base, wasStale)).body)
    } catch (e) {
      if (String(e) === GONE) toast(`${baseName(path).replace(/\.canvas$/i, '')} no longer exists, so the last changes were not saved`)
      else toast(await writeFailure(e))
    } finally {
      writing = false
      settle()
    }
  }

  function record(before: string, finishing = false) {
    if (before === snap()) return
    if (access.readOnly) {
      if (!finishing) canvas = JSON.parse(before)
      return
    }
    history.push(before)
    schedule()
  }

  function apply(state: string) {
    canvas = JSON.parse(state)
    selected = selected.filter((id) => canvas.nodes.some((n) => n.id === id))
    edgeSel = null
    schedule()
  }

  function undo() {
    const prev = history.undo(snap())
    if (prev !== undefined) apply(prev)
  }

  function redo() {
    const next = history.redo(snap())
    if (next !== undefined) apply(next)
  }

  async function reload() {
    if (!canReload(sync())) return void (stale = true)
    try {
      const disk = await readCanvas(path)
      const step = afterRead(sync(), disk)
      if (step === 'wait') stale = true
      if (step !== 'replace') return
      canvas = disk
      adopt(disk)
      history.clear()
      selected = selected.filter((id) => disk.nodes.some((n) => n.id === id))
      edgeSel = null
    } catch (e) {
      fail(e)
    }
  }

  const sameCanvas = (a: string, b: string) => stable(JSON.parse(a)) === stable(JSON.parse(b))

  function restore(k: Kept) {
    const step = restoreStep(k, JSON.stringify(base), sameCanvas)
    if (step === 'clean') return
    if (step === 'conflict') adopt(JSON.parse(k.base))
    canvas = JSON.parse(k.text)
    conflict = step === 'conflict'
    schedule()
  }

  async function reloadDisk() {
    try {
      const disk = await readCanvas(path)
      conflict = false
      canvas = disk
      adopt(disk)
      history.clear()
      selected = selected.filter((id) => disk.nodes.some((n) => n.id === id))
      edgeSel = null
    } catch (e) {
      fail(e)
    }
  }

  function keepMine() {
    conflict = false
    stale = true
    schedule()
  }

  function settle() {
    if (!stale || !canReload(sync())) return
    stale = false
    void reload()
  }

  function local(e: { clientX: number; clientY: number }): Point {
    const r = el!.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }

  const world = (e: { clientX: number; clientY: number }) => toWorld(view, local(e))

  function center(): Point {
    const r = el!.getBoundingClientRect()
    return toWorld(view, { x: r.width / 2, y: r.height / 2 - 40 })
  }

  onMount(() => {
    void loadTargets()
    readCanvas(path).then((c) => {
      if (!alive) return
      canvas = c
      adopt(c)
      depart = arrive(path, { clean: () => !timer && !writing && !unsavedCanvas() && !conflict, adopt: restore })
      const xs = c.nodes.map((n) => n.x)
      const ys = c.nodes.map((n) => n.y)
      if (xs.length) view = { x: 40 - Math.min(...xs), y: 56 - Math.min(...ys), scale: 1 }
    }, fail)
    const offSpace = onSpaceChanged((t) => (t === 'canvas' ? void reload() : (refresh++, void loadTargets())))
    const close = openView(path, { kind: 'canvas', dirty: () => !!timer || writing || unsavedCanvas(), flush: () => (timer ? save() : saving), text: () => JSON.stringify($state.snapshot(canvas)) })
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
      if (e.ctrlKey || e.metaKey) view = zoomAt(view, view.scale * Math.exp(-e.deltaY * 0.002), local(e))
      else view = { ...view, x: view.x - (e.shiftKey ? e.deltaY : e.deltaX), y: view.y - (e.shiftKey ? 0 : e.deltaY) }
    }
    el!.addEventListener('wheel', wheel, { passive: false })
    let offDrop: (() => void) | undefined
    let gone = false
    if (inTauri)
      void getCurrentWebview()
        .onDragDropEvent((e) => {
          if (e.payload.type !== 'drop' || !el) return
          const k = window.devicePixelRatio
          const r = el.getBoundingClientRect()
          const p = { x: e.payload.position.x / k - r.left, y: e.payload.position.y / k - r.top }
          if (p.x < 0 || p.y < 0 || p.x > r.width || p.y > r.height) return
          const at = toWorld(view, p)
          for (const file of e.payload.paths) {
            const rel = underRoot(file, project ?? '')
            if (rel) void addPath(rel, at).catch(fail)
            else if (IMAGE.test(file)) void attachImage(file).then((f) => addFile(f, at), fail)
            else toast('Only images can be added from outside the project')
          }
        })
        .then((fn) => (gone ? fn() : (offDrop = fn)))
    return () => {
      close()
      gone = true
      offDrop?.()
      void offSpace.then((f) => f())
      el?.removeEventListener('wheel', wheel)
    }
  })

  onDestroy(() => {
    alive = false
    depart()
    if (timer) clearTimeout(timer)
    timer = null
    const text = JSON.stringify($state.snapshot(canvas))
    void leave(path, 'canvas', { dirty: () => writing || unsavedCanvas(), text, base: JSON.stringify(base), attempt: () => (conflict ? saving : save()) })
  })

  function hit(p: Point, skip?: string): CanvasNode | undefined {
    const under = canvas.nodes.filter((n) => n.id !== skip && contains(n, p)).reverse()
    return under.find((n) => n.type !== 'group') ?? under[0]
  }

  const at = (p: Point, [width, height]: [number, number]) => ({ x: Math.round(p.x - width / 2), y: Math.round(p.y - height / 2), width, height })

  function add(node: CanvasNode) {
    const before = snap()
    canvas.nodes.push(node)
    selected = [node.id]
    edgeSel = null
    record(before)
  }

  async function imageSize(file: string): Promise<[number, number]> {
    const img = new Image()
    img.src = await readImage(file)
    await img.decode()
    const width = SIZES.image[0]
    return [width, Math.round(Math.min(480, ((width - 24) * img.naturalHeight) / Math.max(1, img.naturalWidth)) + 46)]
  }

  async function addFile(file: string, p: Point, subpath?: string) {
    const size = IMAGE.test(file) ? await imageSize(file).catch(() => undefined) : undefined
    add(fileNode(file, p, subpath, size))
  }

  async function addPath(rel: string, p: Point) {
    const inSpace = underRoot(rel, 'Workspace')
    if (inSpace) return addFile(inSpace, p)
    if (IMAGE.test(rel)) return addFile(await attachImage(absolutePath(rel)), p)
    add({ id: newId(), type: 'text', text: rel, ...at(p, SIZES.text) })
  }

  const addLink = (url: string, p: Point) => add({ id: newId(), type: 'link', url, ...at(p, SIZES.link) })

  $effect(() => {
    if (access.readOnly) tool = 'select'
  })

  function addText(p: Point, sticky: boolean) {
    if (access.readOnly) return
    const [width, height] = SIZES[sticky ? 'sticky' : 'text']
    editBefore = snap()
    const node: CanvasNode = { id: newId(), type: 'text', text: '', x: Math.round(p.x), y: Math.round(p.y), width, height, ...(sticky ? { color: STICKY } : {}) }
    canvas.nodes.push(node)
    selected = [node.id]
    editing = node.id
    tool = 'select'
  }

  function begin(e: PointerEvent, d: Drag) {
    if (access.readOnly && d.kind !== 'pan') return
    drag = d
    el!.setPointerCapture(e.pointerId)
  }

  function surfaceDown(e: PointerEvent) {
    e.preventDefault()
    el!.focus({ preventScroll: true })
    if (e.button === 1 || (e.button === 0 && spaceHeld)) return begin(e, { kind: 'pan', start: local(e), view: { ...view } })
    if (e.button !== 0) return
    const p = world(e)
    edgeSel = null
    if (tool === 'text' || tool === 'sticky') return addText(p, tool === 'sticky')
    if (tool === 'group') return begin(e, { kind: 'group', start: p, to: p })
    selected = []
  }

  function nodeDown(e: PointerEvent, node: CanvasNode) {
    if (e.button === 1 || spaceHeld) return
    e.stopPropagation()
    el!.focus({ preventScroll: true })
    if (e.button !== 0 || editing === node.id) return
    edgeSel = null
    if (tool === 'edge') return begin(e, { kind: 'edge', from: node.id, to: world(e) })
    if (e.shiftKey) selected = selected.includes(node.id) ? selected.filter((id) => id !== node.id) : [...selected, node.id]
    else if (!selected.includes(node.id)) selected = [node.id]
    const moving = new Set(selected)
    for (const id of selected) {
      const g = byId.get(id)
      if (g?.type === 'group') for (const n of canvas.nodes) if (n.id !== g.id && inside(n, g)) moving.add(n.id)
    }
    const origin: Record<string, Point> = {}
    for (const id of moving) {
      const n = byId.get(id)
      if (n) origin[id] = { x: n.x, y: n.y }
    }
    begin(e, { kind: 'move', start: world(e), origin, before: snap() })
  }

  function handleDown(e: PointerEvent, node: CanvasNode, corner: Corner) {
    e.stopPropagation()
    if (e.button !== 0) return
    begin(e, { kind: 'resize', id: node.id, corner, start: world(e), box: { x: node.x, y: node.y, width: node.width, height: node.height }, before: snap() })
  }

  function pointerMove(e: PointerEvent) {
    if (!drag) return
    if (drag.kind === 'pan') {
      const p = local(e)
      view = { ...drag.view, x: drag.view.x + p.x - drag.start.x, y: drag.view.y + p.y - drag.start.y }
      return
    }
    const p = world(e)
    if (drag.kind === 'move') {
      const dx = Math.round(p.x - drag.start.x)
      const dy = Math.round(p.y - drag.start.y)
      for (const [id, o] of Object.entries(drag.origin)) {
        const n = byId.get(id)
        if (n) Object.assign(n, { x: o.x + dx, y: o.y + dy })
      }
    } else if (drag.kind === 'resize') {
      const n = byId.get(drag.id)
      const box = resize(drag.box, drag.corner, p.x - drag.start.x, p.y - drag.start.y)
      if (n) Object.assign(n, { x: Math.round(box.x), y: Math.round(box.y), width: Math.round(box.width), height: Math.round(box.height) })
    } else drag.to = p
  }

  function pointerUp() {
    const d = drag
    drag = null
    if (!d) return
    if (d.kind === 'move' || d.kind === 'resize') {
      snapEdges(canvas, new Set(d.kind === 'move' ? Object.keys(d.origin) : [d.id]))
      record(d.before, true)
    } else if (d.kind === 'edge') {
      const from = byId.get(d.from)
      const to = hit(d.to, d.from)
      if (from && to) {
        const before = snap()
        const [fromSide, toSide] = sides(from, to)
        canvas.edges.push({ id: newId(), fromNode: from.id, fromSide, toNode: to.id, toSide })
        record(before, true)
      }
      tool = 'select'
    } else if (d.kind === 'group') {
      let box = rectFrom(d.start, d.to)
      if (box.width < MIN_SIZE || box.height < MIN_SIZE) box = { x: d.start.x, y: d.start.y, width: 400, height: 300 }
      editBefore = snap()
      const node: CanvasNode = { id: newId(), type: 'group', label: 'Group', x: Math.round(box.x), y: Math.round(box.y), width: Math.round(box.width), height: Math.round(box.height) }
      canvas.nodes.unshift(node)
      selected = [node.id]
      editing = node.id
      tool = 'select'
    }
    settle()
  }

  function startEdit(node: CanvasNode): void {
    if (node.type !== 'text' && node.type !== 'group') return openNode(node)
    if (access.readOnly) return
    editBefore = snap()
    selected = [node.id]
    editing = node.id
  }

  function endEdit(node: CanvasNode) {
    if (editing !== node.id) return
    editing = null
    if (node.type === 'text' && !node.text?.trim()) removeNodes(canvas, new Set([node.id]))
    if (node.type === 'group' && !node.label?.trim()) delete node.label
    record(editBefore, true)
    settle()
  }

  function startLabel(edge: CanvasEdge) {
    if (access.readOnly) return
    editBefore = snap()
    edgeSel = edge.id
    labeling = edge.id
  }

  function endLabel(edge: CanvasEdge) {
    if (labeling !== edge.id) return
    labeling = null
    if (!edge.label?.trim()) delete edge.label
    record(editBefore, true)
    settle()
  }

  function removeSelection() {
    if (access.readOnly) return
    const before = snap()
    if (edgeSel) canvas.edges = canvas.edges.filter((e) => e.id !== edgeSel)
    removeNodes(canvas, new Set(selected))
    selected = []
    edgeSel = null
    record(before)
  }

  function front(node: CanvasNode) {
    const before = snap()
    const i = canvas.nodes.findIndex((n) => n.id === node.id)
    canvas.nodes.push(...canvas.nodes.splice(i, 1))
    record(before)
  }

  const spacePath = (file: string) => `Workspace/${file}`

  function openNode(node: CanvasNode): void {
    const kind = kindOf(node)
    if (node.type === 'text' || node.type === 'group') return startEdit(node)
    if (node.type === 'link') return void openUrl(node.url ?? '').catch(fail)
    if (kind === 'unknown') return
    if (kind === 'image' || kind === 'file') return void openPath(spacePath(node.file ?? '')).catch(fail)
    void openFile(spacePath(node.file ?? '')).catch(fail)
  }

  function checkTask(node: CanvasNode, line: number) {
    const before = snap()
    if (toggleNodeTask(canvas, node.id, line)) record(before)
  }

  function openTarget(target: string) {
    const file = resolveTarget(target)
    if (!file) return toast(`${target.split('#')[0]} doesn't exist yet`)
    if (IMAGE.test(file)) void openPath(spacePath(file)).catch(fail)
    else void openFile(spacePath(file)).catch(fail)
  }

  function sendToChat(node: CanvasNode) {
    if (node.type === 'text') return void ask({ text: node.text ?? '' }).catch(fail)
    if (node.type === 'link') return void ask({ text: node.url ?? '' }).catch(fail)
    void ask({ file: spacePath(node.file ?? ''), text: kindOf(node) === 'card' ? `${node.file}${node.subpath}` : undefined }).catch(fail)
  }

  function nodeMenu(e: MouseEvent, node: CanvasNode) {
    e.preventDefault()
    e.stopPropagation()
    if (!selected.includes(node.id)) selected = [node.id]
    edgeSel = null
    const action = mdAction(e.target)
    const inner: MenuItem[] = []
    if (action?.kind === 'check') inner.push({ label: 'Toggle task', run: () => checkTask(node, action.line), disabled: node.type !== 'text', hint: node.type !== 'text' ? 'Notes are read-only here' : undefined })
    else if (action?.kind === 'open') inner.push({ label: 'Open link', run: () => openTarget(action.target) })
    else if (action?.kind === 'url') inner.push({ label: 'Open link', run: () => void openUrl(action.url).catch(fail) })
    if (inner.length) inner.push({ separator: true })
    menu = {
      x: e.clientX,
      y: e.clientY,
      label: 'Node',
      items: [
        ...inner,
        { label: 'Open', run: () => openNode(node), disabled: kindOf(node) === 'unknown', hint: kindOf(node) === 'unknown' ? 'Fluw can\'t open this kind of node' : undefined },
        { label: 'Send to chat', run: () => sendToChat(node), disabled: node.type === 'group' || kindOf(node) === 'unknown', hint: node.type === 'group' || kindOf(node) === 'unknown' ? 'Nothing to send from this node' : undefined },
        { label: 'Bring to front', run: () => front(node) },
        { separator: true },
        { label: 'Delete', keys: 'Delete', run: removeSelection },
      ],
    }
  }

  function edgeDown(e: PointerEvent, edge: CanvasEdge) {
    if (e.button === 1 || spaceHeld) return
    e.stopPropagation()
    el!.focus({ preventScroll: true })
    edgeSel = edge.id
    selected = []
  }

  function edgeMenu(e: MouseEvent, edge: CanvasEdge) {
    e.preventDefault()
    e.stopPropagation()
    edgeSel = edge.id
    selected = []
    menu = {
      x: e.clientX,
      y: e.clientY,
      label: 'Connection',
      items: [
        { label: edge.label ? 'Edit label' : 'Add label', run: () => startLabel(edge) },
        { separator: true },
        { label: 'Delete', keys: 'Delete', run: removeSelection },
      ],
    }
  }

  async function pickComputer() {
    const chosen = await open({ multiple: false, filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg'] }] })
    if (typeof chosen === 'string') await addFile(await attachImage(chosen), center())
  }

  const none = (label: string): MenuItem[] => [{ label, run: () => {}, disabled: true }]

  async function picker(t: Tool, pos: { x: number; y: number }) {
    const files = await listFiles()
    const place = (file: string) => () => void addFile(file, center()).catch(fail)
    let items: MenuItem[]
    if (t === 'image') {
      const attached = await listAttachedImages()
      const images = [...files.filter((f) => IMAGE.test(f.path)).map((f) => f.path), ...attached].map((file) => ({ label: file, run: place(file) }))
      items = [{ label: 'From your computer', run: () => void pickComputer().catch(fail), disabled: !inTauri, hint: inTauri ? undefined : 'Only in the app' }, { separator: true }, ...(images.length ? images : none('No images in the workspace'))]
    } else if (t === 'note') {
      const notes = files.filter((f) => f.tool !== 'kanban' && /\.md$/i.test(f.path)).map((f) => ({ label: f.path, run: place(f.path) }))
      items = notes.length ? notes : none('No notes yet')
    } else {
      const boards = files.filter((f) => f.tool === 'kanban').map((f) => ({ label: titleOf(f.path), run: () => void cards(f.path, pos).catch(fail) }))
      items = boards.length ? boards : none('No boards yet')
    }
    menu = { ...pos, items, label: TOOLS.find((x) => x.id === t)!.label }
  }

  async function cards(file: string, pos: { x: number; y: number }) {
    const board = await readBoard(file)
    const items = board.columns.flatMap((c) => c.cards.map((card) => ({ label: `${c.title} · ${cardTitle(card.text)}`, run: () => void addFile(file, center(), `#^${card.id}`) })))
    menu = { ...pos, items: items.length ? items : none('No cards on this board'), label: titleOf(file) }
  }

  function choose(e: MouseEvent, t: Tool) {
    if (!PICKERS.includes(t)) return void (tool = t)
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    void picker(t, { x: r.left, y: r.top - 8 }).catch(fail)
  }

  const typing = (e: Event) => !!(e.target as HTMLElement).closest('input, textarea')

  function keydown(e: KeyboardEvent) {
    if (typing(e) || (e.key === ' ' && e.target !== el)) return
    const mod = e.ctrlKey || e.metaKey
    const k = e.key.toLowerCase()
    if (e.key === ' ') spaceHeld = true
    else if (access.readOnly && (mod || e.key === 'Delete' || e.key === 'Backspace')) return
    else if (mod && k === 'z') e.shiftKey ? redo() : undo()
    else if (mod && k === 'y') redo()
    else if (e.key === 'Delete' || e.key === 'Backspace') removeSelection()
    else if (e.key === 'Escape') {
      selected = []
      edgeSel = null
      tool = 'select'
    } else return
    e.preventDefault()
  }

  function paste(e: ClipboardEvent) {
    if (typing(e) || access.readOnly) return
    const text = e.clipboardData?.getData('text/plain').trim()
    if (!text) return
    e.preventDefault()
    if (/^https?:\/\/\S+$/.test(text)) return addLink(text, center())
    add({ id: newId(), type: 'text', text, ...at(center(), SIZES.text) })
  }

  function dragOver(e: DragEvent) {
    if (!e.dataTransfer?.types.some((t) => DROP_TYPES.includes(t))) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'copy'
  }

  function drop(e: DragEvent) {
    if (access.readOnly) return
    const dt = e.dataTransfer
    if (!dt?.types.some((t) => DROP_TYPES.includes(t))) return
    e.preventDefault()
    const p = world(e)
    const fromSpace = dt.getData('text/x-fluw-space')
    const fromTree = dt.getData('text/x-fluw-path')
    const url = dt.getData('text/uri-list').split(/\r?\n/)[0]?.trim()
    if (fromSpace) void addPath(underRoot(fromSpace, project ?? '') ?? fromSpace, p).catch(fail)
    else if (fromTree) void addPath(fromTree, p).catch(fail)
    else if (url) addLink(url, p)
  }

  const edgeColor = (node: CanvasNode) => (node.color && kindOf(node) !== 'sticky' ? (TINT[node.color] ?? node.color) : undefined)

  function edgeGeo(edge: CanvasEdge) {
    const from = byId.get(edge.fromNode)
    const to = byId.get(edge.toNode)
    if (!from || !to) return null
    const [fs, ts] = sides(from, to)
    const as = (edge.fromSide as Side | undefined) ?? fs
    const bs = (edge.toSide as Side | undefined) ?? ts
    const a = anchor(from, as)
    const b = anchor(to, bs)
    return { d: edgePath(a, as, b, bs), arrow: edge.toEnd === 'none' ? null : arrowPath(b, bs), mid: midpoint(a, as, b, bs) }
  }

  const draft = $derived.by(() => {
    if (drag?.kind !== 'edge') return null
    const from = byId.get(drag.from)
    if (!from) return null
    const side = sides(from, { ...drag.to, width: 0, height: 0 })[0]
    return edgePath(anchor(from, side), side, drag.to, null)
  })

  const focusIn = (node: HTMLInputElement | HTMLTextAreaElement) => {
    node.focus({ preventScroll: true })
    node.select()
  }

  const blurOn = (keys: string[]) => (e: KeyboardEvent) => keys.includes(e.key) && (e.currentTarget as HTMLElement).blur()
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  bind:this={el}
  class="surface"
  class:grab={spaceHeld}
  class:panning={drag?.kind === 'pan'}
  class:cross={tool !== 'select'}
  role="application"
  aria-label="Canvas"
  tabindex="0"
  style:background-size="{20 * view.scale}px {20 * view.scale}px"
  style:background-position="{view.x}px {view.y}px"
  onpointerdown={surfaceDown}
  onpointermove={pointerMove}
  onpointerup={pointerUp}
  onpointercancel={pointerUp}
  onkeydown={keydown}
  onkeyup={(e) => e.key === ' ' && (spaceHeld = false)}
  onblur={() => (spaceHeld = false)}
  onpaste={paste}
  ondragover={dragOver}
  ondrop={drop}
  oncontextmenu={(e) => e.preventDefault()}
>
  <div class="world" style:transform="translate({view.x}px, {view.y}px) scale({view.scale})">
    {#each groups as node (node.id)}
      <div
        class="group"
        class:sel={selected.includes(node.id)}
        role="group"
        aria-label={node.label || 'Group'}
        style:left="{node.x}px"
        style:top="{node.y}px"
        style:width="{node.width}px"
        style:height="{node.height}px"
        onpointerdown={(e) => nodeDown(e, node)}
        ondblclick={() => startEdit(node)}
        oncontextmenu={(e) => nodeMenu(e, node)}
      >
        {#if editing === node.id}
          <input class="glabel" bind:value={node.label} use:focusIn aria-label="Group name" spellcheck="false" onblur={() => endEdit(node)} onkeydown={blurOn(['Enter', 'Escape'])} onpointerdown={(e) => e.stopPropagation()} />
        {:else}
          <span class="glabel">{node.label || 'Group'}</span>
        {/if}
        {#if single === node.id}{@render handles(node)}{/if}
      </div>
    {/each}

    <svg class="links" aria-hidden="true">
      {#each canvas.edges as edge (edge.id)}
        {@const g = edgeGeo(edge)}
        {#if g}
          <g class="edge" class:sel={edgeSel === edge.id}>
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <path class="hitline" d={g.d} onpointerdown={(e) => edgeDown(e, edge)} ondblclick={() => startLabel(edge)} oncontextmenu={(e) => edgeMenu(e, edge)} />
            <path d={g.d} />
            {#if g.arrow}<path d={g.arrow} />{/if}
          </g>
        {/if}
      {/each}
      {#if draft}<path class="draft" d={draft} />{/if}
      {#if drag?.kind === 'group'}
        {@const r = rectFrom(drag.start, drag.to)}
        <rect class="draft" x={r.x} y={r.y} width={r.width} height={r.height} rx="14" />
      {/if}
    </svg>

    {#each canvas.edges as edge (edge.id)}
      {@const g = edge.label || labeling === edge.id ? edgeGeo(edge) : null}
      {#if g && labeling === edge.id}
        <input class="elabel" style:left="{g.mid.x}px" style:top="{g.mid.y}px" bind:value={edge.label} use:focusIn aria-label="Connection label" spellcheck="false" onblur={() => endLabel(edge)} onkeydown={blurOn(['Enter', 'Escape'])} onpointerdown={(e) => e.stopPropagation()} />
      {:else if g}
        <span class="elabel" class:sel={edgeSel === edge.id} role="button" tabindex="-1" style:left="{g.mid.x}px" style:top="{g.mid.y}px" onpointerdown={(e) => edgeDown(e, edge)} ondblclick={() => startLabel(edge)} oncontextmenu={(e) => edgeMenu(e, edge)}>{edge.label}</span>
      {/if}
    {/each}

    {#each others as node (node.id)}
      {@const kind = kindOf(node)}
      <div
        class="node"
        class:sticky={kind === 'sticky'}
        class:colored={!!edgeColor(node)}
        class:sel={selected.includes(node.id)}
        class:editing={editing === node.id}
        role="group"
        aria-label={node.text || node.file || node.url || 'Node'}
        style:left="{node.x}px"
        style:top="{node.y}px"
        style:width="{node.width}px"
        style:height="{node.height}px"
        style:--edge={edgeColor(node)}
        onpointerdown={(e) => nodeDown(e, node)}
        ondblclick={() => startEdit(node)}
        oncontextmenu={(e) => nodeMenu(e, node)}
      >
        {#if editing === node.id}
          <textarea bind:value={node.text} use:focusIn aria-label="Text" spellcheck="false" onblur={() => endEdit(node)} onkeydown={blurOn(['Escape'])}></textarea>
        {:else}
          <div class="body"><NodeBody {node} {kind} {refresh} oncheck={(line) => checkTask(node, line)} onopen={openTarget} onurl={(url) => void openUrl(url).catch(fail)} /></div>
          {#if single === node.id}{@render handles(node)}{/if}
        {/if}
      </div>
    {/each}
  </div>

  {#if !access.readOnly}
  <div class="tools" role="toolbar" aria-label="Canvas tools" tabindex="-1" onpointerdown={(e) => e.stopPropagation()}>
    {#each TOOLS as t (t.id)}
      {@const Icon = t.icon}
      <button class:on={tool === t.id} aria-label={t.label} aria-pressed={tool === t.id} use:tip={t.label} onclick={(e) => choose(e, t.id)}>
        <Icon size={16} strokeWidth={1.5} />
      </button>
    {/each}
  </div>
  {/if}
  <button class="zoom" use:tip={'Reset zoom'} onpointerdown={(e) => e.stopPropagation()} onclick={() => el && (view = zoomAt(view, 1, { x: el.clientWidth / 2, y: el.clientHeight / 2 }))}>{Math.round(view.scale * 100)}%</button>
</div>

{#if conflict}<div class="disk"><DiskBar onreload={() => void reloadDisk()} onkeep={keepMine} /></div>{/if}

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => (menu = null)} />
{/if}

{#snippet handles(node: CanvasNode)}
  {#each CORNERS as corner (corner)}
    <span class="handle {corner}" role="presentation" onpointerdown={(e) => handleDown(e, node, corner)}></span>
  {/each}
{/snippet}

<style>
  .disk { position: absolute; top: 0; left: 0; right: 0; z-index: 3; display: grid; }
  .surface {
    position: absolute;
    inset: 0;
    overflow: clip;
    outline: none;
    background-color: var(--well);
    background-image: radial-gradient(rgb(236 236 236 / .07) 1px, transparent 1px);
    touch-action: none;
    user-select: none;
  }
  .surface.cross { cursor: crosshair; }
  .surface.grab, .surface.grab .node, .surface.grab .group { cursor: grab; }
  .surface.panning, .surface.panning .node, .surface.panning .group { cursor: grabbing; }
  .world { position: absolute; left: 0; top: 0; transform-origin: 0 0; }
  .node {
    position: absolute;
    padding: 12px;
    border-radius: 10px;
    background: var(--raised);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / .05), 0 1px 2px rgb(0 0 0 / .3);
    font-size: 13px;
    line-height: 20px;
    color: var(--t2);
  }
  .node.sticky { background: #3b3423; color: #e8dcb6; }
  .node.colored { box-shadow: inset 0 0 0 1.5px var(--edge), 0 1px 2px rgb(0 0 0 / .3); }
  .node.sel { box-shadow: 0 0 0 1.5px var(--acc), 0 1px 2px rgb(0 0 0 / .3); }
  .node.editing { padding: 0; }
  .body { display: flex; flex-direction: column; height: 100%; overflow: hidden; }
  textarea {
    display: block;
    width: 100%;
    height: 100%;
    resize: none;
    border: 0;
    outline: none;
    padding: 12px;
    border-radius: inherit;
    background: transparent;
    color: inherit;
    font: inherit;
    user-select: text;
  }
  .group { position: absolute; border-radius: 14px; box-shadow: inset 0 0 0 1.5px rgb(236 236 236 / .14); background: rgb(236 236 236 / .02); }
  .group.sel { box-shadow: inset 0 0 0 1.5px var(--acc); }
  .glabel { position: absolute; top: -24px; left: 4px; height: 20px; font: 12px/20px var(--font-ui); color: var(--t3); white-space: nowrap; }
  input.glabel, input.elabel { border: 0; outline: none; padding: 0 6px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); box-shadow: 0 0 0 1px var(--acc); user-select: text; }
  input.glabel { left: 0; width: 200px; }
  .links { position: absolute; left: 0; top: 0; width: 1px; height: 1px; overflow: visible; pointer-events: none; }
  .links path { fill: none; stroke: var(--t3); stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
  .edge.sel path { stroke: var(--acc-t); }
  .links .hitline { stroke: transparent; stroke-width: 12; pointer-events: stroke; }
  .links .draft { fill: none; stroke: var(--acc-t); stroke-width: 1.5; stroke-dasharray: 4 4; }
  .elabel {
    position: absolute;
    transform: translate(-50%, -50%);
    height: 20px;
    padding: 0 6px;
    border-radius: var(--r-key);
    background: var(--well);
    font: 12px/20px var(--font-ui);
    color: var(--t2);
    white-space: nowrap;
  }
  .elabel.sel { color: var(--acc-t); }
  input.elabel { width: 140px; }
  .handle { position: absolute; z-index: 1; width: 8px; height: 8px; border-radius: 2px; background: var(--t1); box-shadow: 0 0 0 1.5px var(--acc); }
  .handle.nw { left: -4px; top: -4px; cursor: nwse-resize; }
  .handle.se { right: -4px; bottom: -4px; cursor: nwse-resize; }
  .handle.ne { right: -4px; top: -4px; cursor: nesw-resize; }
  .handle.sw { left: -4px; bottom: -4px; cursor: nesw-resize; }
  .tools {
    position: absolute;
    left: max(16px, min(calc(50% - 140px), calc(100% - 370px)));
    bottom: 16px;
    display: flex;
    gap: 2px;
    padding: 4px;
    border-radius: 10px;
    background: var(--raised);
    box-shadow: 0 6px 20px rgb(0 0 0 / .35), inset 0 0 0 1px var(--hair);
  }
  .tools button {
    width: 32px;
    height: 32px;
    border-radius: var(--r-ctl);
    display: grid;
    place-items: center;
    color: var(--t3);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .tools button:hover { color: var(--t1); }
  .tools button.on { background: var(--fill); color: var(--t1); }
  .zoom {
    position: absolute;
    right: 16px;
    bottom: 16px;
    padding: 6px 10px;
    border-radius: var(--r-ctl);
    background: var(--raised);
    font: 12px var(--font-code);
    font-variant-numeric: tabular-nums;
    color: var(--t3);
  }
  .zoom:hover { color: var(--t1); }
</style>

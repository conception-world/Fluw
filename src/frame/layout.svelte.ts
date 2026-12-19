import { DEFAULT_LAYOUT, effectiveLayout, fromStored, showSideView, type Effective, type Focus, type Layout, type View } from '../lib/layout'
import { layoutGet, layoutSet, project } from '../lib/ipc'
import { toast } from '../ui/toast.svelte'

export const frame = $state<{ layout: Layout; focus: Focus; overlay: boolean; effective: Effective }>({
  layout: { ...DEFAULT_LAYOUT },
  focus: 'chat',
  overlay: false,
  effective: effectiveLayout(DEFAULT_LAYOUT, { width: 1280, height: 800 }, 'chat'),
})

export function setFocus(focus: Focus) {
  if (frame.focus !== focus) frame.focus = focus
}

let timer = 0
let pending: Layout | null = null

export async function loadLayout() {
  if (!project) return
  frame.layout = fromStored(await layoutGet(project).catch(() => ({})))
}

function save(): Promise<void> {
  clearTimeout(timer)
  const next = pending
  pending = null
  if (!next || !project) return Promise.resolve()
  return layoutSet(project, next).catch((e) => toast(`Couldn't save the layout: ${e}`))
}

export function setLayout(next: Layout, options: { now?: boolean } = {}) {
  frame.layout = next
  pending = next
  if (options.now) save()
  else {
    clearTimeout(timer)
    timer = window.setTimeout(save, 300)
  }
}

export function flushLayout(): Promise<void> {
  return save()
}

export function showSide(view: View) {
  setLayout(showSideView(frame.layout, view), { now: true })
  frame.overlay = frame.effective.side.mode === 'overlay'
}

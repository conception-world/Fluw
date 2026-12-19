import { joinRoot, tabKey, underRoot } from '../editor/tabs'
import { forget, keep, kept, keptEntries, skipLeave, type Kept } from './unsaved.svelte'
import { project } from '../lib/ipc'
import { toast } from '../ui/toast.svelte'
import type { Renamed } from './types'

export type OpenView = { kind: Kept['kind']; dirty: () => boolean; flush: () => Promise<unknown>; text?: () => string }

const open = new Set<OpenView & { path: string; raw: string }>()

const under = (path: string, target: string) => path === target || path.startsWith(`${target}/`)

const relative = (raw: string) => underRoot(raw, project ?? '') ?? raw

const affected = (target: string) => [...open].filter((v) => under(v.path, target))

export function openView(path: string, view: OpenView): () => void {
  const entry = { ...view, path: relative(path), raw: path }
  open.add(entry)
  return () => open.delete(entry)
}

export const viewDirtyUnder = (target: string) => affected(target).some((v) => v.dirty()) || keptEntries().some(([raw]) => under(relative(raw), target))

export async function flushUnder(target: string): Promise<void> {
  await Promise.all(affected(target).map((v) => v.flush()))
}

export const unsavedKeys = (): string[] => [
  ...new Set([...[...open].filter((v) => v.dirty()).map((v) => tabKey(v.kind, v.raw)), ...keptEntries().map(([raw, k]) => tabKey(k.kind, raw))]),
]

export const viewDirtyAt = (raw: string) => [...open].some((v) => v.raw === raw && v.dirty())

export type Content = Pick<Kept, 'kind' | 'text'>

export const viewContent = (raw: string): Content | null => {
  const stored = kept(raw)
  if (stored) return { kind: stored.kind, text: stored.text }
  const views = [...open].filter((v) => v.raw === raw && v.text)
  const view = views.find((v) => v.dirty()) ?? views[0]
  return view ? { kind: view.kind, text: view.text!() } : null
}

const dirtyWith = (raw: string, text: string) => [...open].some((v) => v.raw === raw && v.dirty() && v.text?.() === text)

export function copied(raw: string, text: string, closing: boolean) {
  if (kept(raw)?.text === text) forget(raw)
  if (closing && dirtyWith(raw, text)) skipLeave(raw)
}

export function discardView(raw: string) {
  forget(raw)
  if (viewDirtyAt(raw)) skipLeave(raw)
}

export function moveKept(from: string, to: string) {
  for (const [raw, { kind, text, base }] of keptEntries()) {
    const rel = relative(raw)
    if (!under(rel, from) || rel === raw) continue
    forget(raw)
    keep(joinRoot(project ?? '', to + rel.slice(from.length)), kind, text, base)
  }
}

export const flushAll = () => Promise.all([...open].map((v) => v.flush())).then(() => {})

const notes = (n: number) => `${n} ${n === 1 ? 'note' : 'notes'}`

export function linkToast(r: Renamed | undefined) {
  if (r?.failed.length) toast(`Couldn't update links in ${notes(r.failed.length)}`)
  else if (r?.links) toast(`Updated links in ${notes(r.links)}`)
}

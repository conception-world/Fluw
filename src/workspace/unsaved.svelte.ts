import { access } from '../lib/access.svelte'

export type Kept = { kind: 'note' | 'canvas' | 'board'; text: string; base: string }

export type Leaving = { dirty: () => boolean; text: string; base: string; attempt: () => Promise<unknown> }

export type Taker = { clean: () => boolean; adopt: (k: Kept) => void }

export const unsaved = $state<{ items: Record<string, Kept> }>({ items: {} })

const skipping = new Set<string>()
const takers = new Map<string, Set<Taker>>()

export function keep(path: string, kind: Kept['kind'], text: string, base = '') {
  unsaved.items[path] = { kind, text, base }
}

export function take(path: string): Kept | null {
  skipping.delete(path)
  const found = unsaved.items[path] ?? null
  delete unsaved.items[path]
  return found
}

export const kept = (path: string): Kept | null => unsaved.items[path] ?? null

export const keptEntries = () => Object.entries(unsaved.items)

export const forget = (path: string) => void delete unsaved.items[path]

export const skipLeave = (path: string) => void skipping.add(path)

export function restoreStep(k: Kept, disk: string, same = (a: string, b: string) => a === b): 'clean' | 'restore' | 'conflict' {
  if (same(disk, k.text)) return 'clean'
  return same(disk, k.base) ? 'restore' : 'conflict'
}

export function arrive(path: string, taker: Taker): () => void {
  const found = take(path)
  if (found) taker.adopt(found)
  const set = takers.get(path) ?? new Set<Taker>()
  set.add(taker)
  takers.set(path, set)
  return () => {
    set.delete(taker)
    if (!set.size && takers.get(path) === set) takers.delete(path)
  }
}

export async function leave(path: string, kind: Kept['kind'], view: Leaving): Promise<void> {
  if (skipping.delete(path) || !view.dirty()) return
  const entry: Kept = { kind, text: view.text, base: view.base }
  unsaved.items[path] = entry
  if (!access.readOnly) await view.attempt().catch(() => {})
  const now = unsaved.items[path]
  if (!now || now.text !== entry.text || now.base !== entry.base) return
  if (!view.dirty()) return forget(path)
  const other = [...(takers.get(path) ?? [])].find((t) => t.clean())
  if (!other) return
  forget(path)
  other.adopt(entry)
}

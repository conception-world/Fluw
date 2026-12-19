import { fsCreateDir, fsCreateFile, fsListDir, fsRename, fsTrash, type Entry } from './fs'
import { toast } from '../ui/toast.svelte'
import { flushUnder, linkToast } from '../workspace/views'

export const parentOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))

export const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)

export const joinPath = (dir: string, name: string) => (dir ? `${dir}/${name}` : name)

export const isInside = (path: string, dir: string) => path.startsWith(`${dir}/`)

export const validName = (name: string) => {
  const n = name.trim()
  return n !== '' && n !== '.' && n !== '..' && !/[\\/:*?"<>|]/.test(n)
}

export const sortEntries = (entries: Entry[]): Entry[] =>
  [...entries].sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))

export function dirsToReload(paths: string[], openDirs: string[]): string[] {
  const loaded = new Set(['', ...openDirs])
  const wanted = paths.length === 0 ? loaded : new Set(paths.map(parentOf).filter((d) => loaded.has(d)))
  return [...wanted].sort((a, b) => a.split('/').length - b.split('/').length)
}

export function remap(path: string, from: string, to: string): string {
  if (path === from) return to
  return isInside(path, from) ? to + path.slice(from.length) : path
}

export type Pending = { kind: 'file' | 'dir'; parent: string } | { kind: 'rename'; path: string }

export type Row = { entry: Entry; depth: number }

export const tree = $state<{
  entries: Record<string, Entry[]>
  open: Record<string, boolean>
  selected: string | null
  pending: Pending | null
  drop: string | null
}>({ entries: {}, open: {}, selected: null, pending: null, drop: null })

export const hooks = {
  open: (_path: string) => {},
  moved: (_from: string, _to: string) => {},
  removed: (_path: string) => {},
}

const fail = (e: unknown) => toast(String(e))

export function rows(dir = '', depth = 0): Row[] {
  return (tree.entries[dir] ?? []).flatMap((entry) =>
    entry.dir && tree.open[entry.path] ? [{ entry, depth }, ...rows(entry.path, depth + 1)] : [{ entry, depth }],
  )
}

export function entryOf(path: string): Entry | undefined {
  return tree.entries[parentOf(path)]?.find((e) => e.path === path)
}

const latest = new Map<string, number>()

export async function loadDir(dir: string) {
  const ticket = (latest.get(dir) ?? 0) + 1
  latest.set(dir, ticket)
  try {
    const list = sortEntries(await fsListDir(dir))
    if (latest.get(dir) === ticket) tree.entries[dir] = list
  } catch (e) {
    if (dir) tree.open[dir] = false
    fail(e)
  }
}

export function resetTree() {
  tree.entries = {}
  tree.open = {}
  tree.selected = null
  tree.pending = null
  tree.drop = null
  return loadDir('')
}

export async function toggle(path: string) {
  if (tree.open[path]) {
    tree.open[path] = false
    return
  }
  if (tree.entries[path]) {
    tree.open[path] = true
    await loadDir(path)
    return
  }
  await loadDir(path)
  if (tree.entries[path]) tree.open[path] = true
}

export async function reload(paths: string[]) {
  const open = Object.keys(tree.open).filter((k) => tree.open[k])
  for (const dir of dirsToReload(paths, open)) await loadDir(dir)
}

export async function startCreate(kind: 'file' | 'dir') {
  const sel = tree.selected
  const parent = sel === null ? '' : entryOf(sel)?.dir ? sel : parentOf(sel)
  if (parent && !tree.open[parent]) await toggle(parent)
  tree.pending = { kind, parent }
}

export function startRename() {
  if (tree.selected) tree.pending = { kind: 'rename', path: tree.selected }
}

export async function commitCreate(name: string) {
  const pending = tree.pending
  tree.pending = null
  if (!pending || pending.kind === 'rename' || !validName(name)) return
  const path = joinPath(pending.parent, name.trim())
  try {
    await (pending.kind === 'file' ? fsCreateFile(path) : fsCreateDir(path))
    await loadDir(pending.parent)
    tree.selected = path
    if (pending.kind === 'file') hooks.open(path)
  } catch (e) {
    fail(e)
  }
}

function remapKeys<T>(record: Record<string, T>, from: string, to: string) {
  for (const key of Object.keys(record)) {
    const next = remap(key, from, to)
    if (next === key) continue
    record[next] = record[key]
    delete record[key]
  }
}

export async function relocate(from: string, to: string) {
  if (to === from || isInside(to, from)) return
  try {
    await flushUnder(/^Workspace\/Vault(\/|$)/.test(from) ? 'Workspace/Vault' : from)
    const moved = await fsRename(from, to)
    for (const key of Object.keys(tree.entries)) if (key === from || isInside(key, from)) delete tree.entries[key]
    remapKeys(tree.open, from, to)
    hooks.moved(from, to)
    linkToast(moved)
    tree.selected = to
    await loadDir(parentOf(from))
    if (parentOf(to) !== parentOf(from)) await loadDir(parentOf(to))
    const reopened = Object.keys(tree.open).filter((k) => tree.open[k] && (k === to || isInside(k, to)))
    for (const dir of dirsToReload([], reopened).filter((d) => reopened.includes(d))) await loadDir(dir)
  } catch (e) {
    fail(e)
  }
}

export async function commitRename(path: string, name: string) {
  tree.pending = null
  if (validName(name)) await relocate(path, joinPath(parentOf(path), name.trim()))
}

export const move = (from: string, toDir: string) => relocate(from, joinPath(toDir, nameOf(from)))

export async function trash(path: string) {
  try {
    await flushUnder(path)
    await fsTrash(path)
    hooks.removed(path)
    if (tree.selected === path) tree.selected = null
    await loadDir(parentOf(path))
  } catch (e) {
    fail(e)
  }
}

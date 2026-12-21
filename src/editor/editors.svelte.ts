import { invoke } from '@tauri-apps/api/core'
import { absolutePath, fsListDir, fsReadText, fsWriteText, onFsChanged } from '../files/fs'
import { choose } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import { inTauri, project } from '../lib/ipc'
import type * as Monaco from 'monaco-editor'
import { loadMonaco } from './lazy'
import { isLuau } from '../chat/text'
import { isInside, remap } from '../files/tree.svelte'
import { copied, discardView, flushAll, moveKept, unsavedKeys, viewContent, viewDirtyAt, viewDirtyUnder } from '../workspace/views'
import { kept } from '../workspace/unsaved.svelte'
import { access, writeFailure } from '../lib/access.svelte'
import { SPACE_KINDS, diffKey, isLiveDiff, isModelFile, joinRoot, parseDiffKey, projectPath, spaceKey, tabKey, tabKind, tabLabel, tabSource, type DiffScope } from './tabs'
import { closeTab, groupOf, openRight, dropPath, focus, newGroups, openIn, othersOf, pathsOf, restore, serialize, splitRight, unreferenced, activePath, type Groups } from './groups'

export const editors = $state<Groups & { drag: { path: string; from: number } | null; reveal: { path: string; line: number; col?: number; len?: number; nonce: number } | null; docs: Record<string, { saved: string; text: string; disk: 'changed' | 'deleted' | null }> }>({
  ...newGroups(),
  drag: null,
  reveal: null,
  docs: {},
})

const models = new Map<string, Monaco.editor.ITextModel>()
let api: typeof import('./monaco').monaco | null = null
let nonce = 0

const languageOf = (path: string) => (isLuau(path) ? 'luau' : undefined)

function attach(path: string, text: string, saved: string) {
  const model = api!.editor.createModel(text, languageOf(path), api!.Uri.file(path))
  models.set(path, model)
  editors.docs[path] = { saved, text, disk: null }
  model.onDidChangeContent(() => {
    editors.docs[path].text = model.getValue()
  })
}

async function ensureModel(path: string) {
  if (models.has(path)) return
  const [text, loaded] = await Promise.all([fsReadText(path), loadMonaco()])
  api = loaded.monaco
  if (!models.has(path)) attach(path, text, text)
}

export async function openFile(path: string, line?: number, group?: number, range?: { col: number; len: number }): Promise<void> {
  if (isModelFile(path)) return openIn(editors, tabKey('model', path), group)
  const routed = line ? null : spaceKey(path, project ?? '')
  if (routed) return openIn(editors, routed, group)
  await ensureModel(path)
  openIn(editors, path, group)
  if (line) editors.reveal = { path, line, ...range, nonce: ++nonce }
}

export const modelOf = (path: string) => models.get(path) ?? null

export const isDirty = (path: string) => {
  const doc = editors.docs[path]
  return !!doc && doc.text !== doc.saved
}

function release(path: string) {
  models.get(path)?.dispose()
  models.delete(path)
  delete editors.docs[path]
}

export function closeFile(path: string) {
  dropPath(editors, path)
  release(path)
}

export function openDiff(scope: DiffScope, path: string, group?: number) {
  openIn(editors, diffKey(scope, path), group)
}

export function openPreview(path: string) {
  openRight(editors, editors.activeGroup, tabKey('preview', path))
}

export function renamePath(from: string, to: string) {
  const hit = (source: string) => source === from || isInside(source, from)
  const moved = (key: string) => {
    const kind = tabKind(key)
    if (kind === 'text' || !hit(projectPath(key, project ?? ''))) return key
    if (SPACE_KINDS.includes(kind)) return tabKey(kind, joinRoot(project ?? '', remap(projectPath(key, project ?? ''), from, to)))
    if (kind === 'diff') return isLiveDiff(key) ? diffKey(parseDiffKey(key)!.scope, remap(tabSource(key), from, to)) : key
    return tabKey(kind, remap(tabSource(key), from, to))
  }
  for (const group of editors.groups) {
    group.tabs = group.tabs.map(moved)
    if (group.active) group.active = moved(group.active)
  }
  moveKept(from, to)
  if (editors.reveal && (editors.reveal.path === from || isInside(editors.reveal.path, from))) editors.reveal = null
  for (const path of [...models.keys()].filter((p) => p === from || isInside(p, from))) {
    const next = remap(path, from, to)
    const { saved, text, disk } = editors.docs[path]
    models.get(path)?.dispose()
    models.delete(path)
    delete editors.docs[path]
    attach(next, text, saved)
    editors.docs[next].disk = disk
    for (const group of editors.groups) {
      group.tabs = group.tabs.map((t) => (t === path ? next : t))
      if (group.active === path) group.active = next
    }
  }
}

export const hasDirtyUnder = (target: string) => viewDirtyUnder(target) || pathsOf(editors).some((p) => (p === target || isInside(p, target)) && isDirty(p))

export function removePath(target: string) {
  for (const path of pathsOf(editors)) {
    if (tabKind(path) === 'diff' && !isLiveDiff(path)) continue
    const source = projectPath(path, project ?? '')
    if (source === target || isInside(source, target)) closeFile(path)
  }
}

export type DiskAction = 'ignore' | 'adopt' | 'reload' | 'ask' | 'deleted'

export function diskAction(s: { dirty: boolean; buffer: string; saved: string; disk: string | null }): DiskAction {
  if (s.disk === null) return 'deleted'
  if (s.disk === s.saved) return 'ignore'
  if (s.disk === s.buffer) return 'adopt'
  return s.dirty ? 'ask' : 'reload'
}

export const saveConflicts = (s: { saved: string; text: string; disk: string | null }) => s.disk !== null && s.disk !== s.saved && s.disk !== s.text

export const isNotFound = (e: unknown) => /os error (2|3)\b|cannot find|no such file|not found/i.test(String(e))

export const dirtyPaths = () => pathsOf(editors).filter(isDirty)

const written = new Map<string, string>()
const queues = new Map<string, Promise<void>>()

function adopt(path: string, disk: string) {
  const doc = editors.docs[path]
  const model = models.get(path)
  if (!doc || !model) return
  if (model.getValue() !== disk) model.pushEditOperations([], [{ range: model.getFullModelRange(), text: disk }], () => null)
  doc.saved = disk
  doc.text = disk
  doc.disk = null
}

async function checkDisk(path: string) {
  let disk: string | null
  try {
    disk = await fsReadText(path)
  } catch (e) {
    if (!isNotFound(e)) return void toast(String(e))
    disk = null
  }
  const doc = editors.docs[path]
  if (!doc) return
  if (disk !== null && disk === written.get(path)) {
    doc.saved = disk
    doc.disk = null
    return
  }
  written.delete(path)
  const action = diskAction({ dirty: isDirty(path), buffer: doc.text, saved: doc.saved, disk })
  if (action === 'deleted') doc.disk = 'deleted'
  else if (action === 'ask') doc.disk = 'changed'
  else if (action === 'reload') adopt(path, disk as string)
  else if (action === 'adopt') {
    doc.saved = disk as string
    doc.disk = null
  } else doc.disk = null
}

export function onDiskChanged(paths: string[]): Promise<void> {
  const all = (paths.length ? paths : Object.keys(editors.docs)).filter((p) => editors.docs[p])
  return Promise.all(
    all.map((path) => {
      const next = (queues.get(path) ?? Promise.resolve()).then(() => checkDisk(path)).catch((e) => toast(String(e)))
      queues.set(path, next)
      void next.then(() => queues.get(path) === next && queues.delete(path))
      return next
    }),
  ).then(() => {})
}

export async function reloadFromDisk(path: string) {
  try {
    adopt(path, await fsReadText(path))
    written.delete(path)
  } catch (e) {
    toast(String(e))
  }
}

export async function keepMine(path: string) {
  try {
    const disk = await fsReadText(path)
    const doc = editors.docs[path]
    if (!doc) return
    doc.saved = disk
    doc.disk = null
  } catch (e) {
    if (isNotFound(e) && editors.docs[path]) editors.docs[path].disk = 'deleted'
    else toast(String(e))
  }
}

export async function saveFile(path: string): Promise<boolean> {
  const doc = editors.docs[path]
  if (!doc) return true
  const text = doc.text
  let disk: string | null = null
  try {
    disk = await fsReadText(path)
  } catch (e) {
    if (!isNotFound(e)) {
      toast(String(e))
      return false
    }
  }
  if (saveConflicts({ saved: doc.saved, text, disk })) {
    const name = path.slice(path.lastIndexOf('/') + 1)
    const answer = await choose({ title: 'This file changed on disk', text: `Save anyway to replace ${name}, or reload to see the new version`, ok: 'Save anyway', alt: 'Reload' })
    if (answer === 'alt') await reloadFromDisk(path)
    if (answer !== 'ok') return false
  }
  written.set(path, text)
  try {
    await fsWriteText(path, text)
  } catch (e) {
    written.delete(path)
    toast(await writeFailure(e))
    return false
  }
  const now = editors.docs[path]
  if (now) {
    now.saved = text
    now.disk = null
  }
  return true
}

export async function saveAll(): Promise<boolean> {
  let ok = true
  for (const path of dirtyPaths()) ok = (await saveFile(path)) && ok
  return ok
}

const activeFile = () => activePath(editors)

export const saveActive = () => {
  const path = activeFile()
  return path ? saveFile(path) : Promise.resolve(true)
}

export async function requestClose(path: string, group = editors.activeGroup) {
  if (editors.groups.some((g) => g.id !== group && g.tabs.includes(path))) return closeTab(editors, group, path)
  if (viewUnsaved(path)) {
    const answer = await choose({ title: `Save changes to ${tabLabel(path)}?`, text: "These changes can't be saved to this folder. Save a copy to keep them", ok: 'Save as…', alt: "Don't save" })
    if (answer === 'cancel') return
    if (answer === 'alt') discardView(tabSource(path))
    else {
      const text = await saveCopy(path).catch(failed)
      if (text == null) return
      copied(tabSource(path), text, true)
    }
    return closeFile(path)
  }
  if (!isDirty(path)) return closeFile(path)
  const name = path.slice(path.lastIndexOf('/') + 1)
  const answer = await choose({ title: `Save changes to ${name}?`, text: access.readOnly ? SAVE_AS_TEXT : 'Your changes will be lost if you do not save them', ok: access.readOnly ? 'Save as…' : 'Save', alt: "Don't save" })
  if (answer === 'cancel') return
  if (answer === 'ok' && !(access.readOnly ? (await saveCopy(path).catch(failed)) != null : await saveFile(path))) return
  closeFile(path)
}

const viewUnsaved = (key: string) => SPACE_KINDS.includes(tabKind(key)) && (!!kept(tabSource(key)) || (access.readOnly && viewDirtyAt(tabSource(key))))

async function closeMany(requested: { id: number; path: string }[]): Promise<boolean> {
  const live = () => requested.filter((c) => groupOf(editors, c.id)?.tabs.includes(c.path))
  const closing = unreferenced(editors, live())
  const dirty = closing.filter(isDirty)
  const views = closing.filter(viewUnsaved)
  if (dirty.length || views.length) {
    const copy = access.readOnly || !dirty.length
    const answer = await choose({
      title: 'Save changes?',
      text: `You have unsaved changes in ${plural(dirty.length + views.length)}${access.readOnly ? `. ${SAVE_AS_TEXT}` : ''}`,
      ok: copy ? 'Save as…' : 'Save',
      alt: "Don't save",
    })
    if (answer === 'cancel') return false
    if (answer === 'alt') for (const key of views) discardView(tabSource(key))
    if (answer === 'ok') {
      if (!access.readOnly) for (const path of dirty) if (!(await saveFile(path))) return false
      for (const key of access.readOnly ? [...dirty, ...views] : views) {
        const text = await saveCopy(key).catch(failed)
        if (text == null) return false
        if (SPACE_KINDS.includes(tabKind(key))) copied(tabSource(key), text, true)
      }
    }
  }
  const items = live()
  const free = unreferenced(editors, items)
  for (const { id, path } of items) closeTab(editors, id, path)
  for (const path of free) release(path)
  return true
}

export async function closeOthers(group: number, path: string) {
  if (await closeMany(othersOf(editors, group, path).map((p) => ({ id: group, path: p })))) focus(editors, group, path)
}

export const closeAllEditors = () => closeMany(editors.groups.flatMap((g) => g.tabs.map((path) => ({ id: g.id, path }))))

export function splitActive() {
  const group = editors.groups.find((g) => g.id === editors.activeGroup)
  if (group?.active) splitRight(editors, group.id, group.active)
}

const exists = async (path: string) => {
  const cut = path.lastIndexOf('/')
  const entries = await fsListDir(path.slice(0, Math.max(0, cut)))
  if (!entries.some((e) => e.path === path)) throw new Error('missing')
}

export async function restoreEditors(stored: unknown) {
  const paths = new Set(((stored as { groups?: { tabs?: unknown[] }[] } | null)?.groups ?? []).flatMap((g) => (Array.isArray(g?.tabs) ? g.tabs : [])).filter((t): t is string => typeof t === 'string'))
  const found = new Set<string>()
  await Promise.all(
    [...paths].map((key) => {
      const load = tabKind(key) === 'diff' ? (parseDiffKey(key) ? Promise.resolve() : Promise.reject(new Error('bad key'))) : tabKind(key) === 'text' ? ensureModel(key) : tabKind(key) === 'model' ? exists(tabSource(key)) : fsReadText(tabSource(key)).then(() => {})
      return load.then(() => found.add(key), () => {})
    }),
  )
  const next = restore(stored, (path) => found.has(path))
  Object.assign(editors, next)
  for (const path of found) if (!pathsOf(editors).includes(path)) release(path)
}

export const editorLayout = () => serialize(editors)

export const canSaveAs = (key: string) => tabKind(key) === 'text' || SPACE_KINDS.includes(tabKind(key))

const SERIALIZER = { board: 'board_text', canvas: 'canvas_text' } as const

const failed = (e: unknown) => {
  toast(String(e))
  return null
}

async function saveCopy(key: string): Promise<string | null> {
  const source = tabSource(key)
  const content = tabKind(key) === 'text' ? { kind: 'text', text: editors.docs[key]?.text } : viewContent(source)
  if (content?.text == null) return null
  const text = inTauri && (content.kind === 'board' || content.kind === 'canvas') ? await invoke<string>(SERIALIZER[content.kind], { value: JSON.parse(content.text) }) : content.text
  const target = inTauri ? await invoke<string | null>('fs_save_as', { defaultPath: absolutePath(source), text }) : source
  if (!target) return null
  toast(`Saved a copy as ${target.slice(Math.max(target.lastIndexOf('/'), target.lastIndexOf('\\')) + 1)}`)
  return content.text
}

export const saveAs = (key: string) => saveCopy(key).then((t) => t != null)

async function saveCopies(keys: string[]): Promise<boolean> {
  for (const key of keys) {
    const text = await saveCopy(key).catch(failed)
    if (text == null) return false
    if (SPACE_KINDS.includes(tabKind(key))) copied(tabSource(key), text, false)
  }
  return true
}

const SAVE_AS_TEXT = "This folder is read-only, so Save as… is the way to keep them"

const plural = (n: number) => `${n} ${n === 1 ? 'file' : 'files'}`

export async function confirmWindowClose(): Promise<boolean> {
  await flushAll().catch((e) => toast(String(e)))
  const keys = [...dirtyPaths(), ...unsavedKeys()]
  if (!keys.length) return true
  const answer = await choose({
    title: 'Save changes?',
    text: `You have unsaved changes in ${plural(keys.length)}${access.readOnly ? `. ${SAVE_AS_TEXT}` : ''}`,
    ok: access.readOnly ? 'Save as…' : 'Save',
    alt: "Don't save",
  })
  if (answer === 'cancel') return false
  if (answer === 'alt') return true
  if (access.readOnly) return saveCopies(keys)
  if (!(await saveAll())) return false
  await flushAll().catch((e) => toast(String(e)))
  const left = [...dirtyPaths(), ...unsavedKeys()]
  if (!left.length) return true
  toast(`Couldn't save ${plural(left.length)} here. Choose where to save a copy`)
  return saveCopies(left)
}

export async function startDiskWatch(): Promise<() => void> {
  if (import.meta.env.DEV && !inTauri) (window as unknown as { __fluwDisk: unknown }).__fluwDisk = { write: fsWriteText, changed: onDiskChanged }
  return onFsChanged((paths) => void onDiskChanged(paths).catch((e) => toast(String(e))))
}

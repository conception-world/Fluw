import { chats, conv, currentMeta } from '../chat/state.svelte'
import type { Changes, FileDiff } from '../chat/types'
import { toast } from '../ui/toast.svelte'
import { confirm } from '../ui/confirm.svelte'
import { defaultBase, latest, othersByPath, othersText, restoreLabel } from './review'
import * as ipc from './ipc'

export const review = $state<{
  open: boolean
  base: string | null
  changes: Changes | null
  selected: string | null
  diff: FileDiff | null
  busy: boolean
  error: string | null
  committing: boolean
  landing: boolean
  others: Record<string, string[]>
}>({ open: false, base: null, changes: null, selected: null, diff: null, busy: false, error: null, committing: false, landing: false, others: {} })

let owner: string | null = null
let usingDefault = true
const gate = latest()

const message = (e: unknown) => (e instanceof Error ? e.message : String(e))

function reset() {
  gate.next()
  review.open = false
  review.base = null
  review.changes = null
  review.selected = null
  review.diff = null
  review.busy = false
  review.error = null
  review.committing = false
  review.others = {}
  owner = null
  usingDefault = true
}

$effect.root(() => {
  $effect(() => {
    if (review.open && owner !== chats.current) reset()
  })
})

const fallbackBase = () => defaultBase(conv.value.items, currentMeta()?.reviewBase ?? null)

async function touchedSince(rev: string, paths: string[]) {
  const id = chats.current
  if (!id || paths.length === 0) return []
  return ipc.chatTouchedByOthers(id, paths, await ipc.reviewPointTime(rev))
}

type Dialog = { title: string; text: string; ok: string }

async function ask(rev: string, paths: string[], verb: 'Restoring' | 'Discarding', plain: Dialog | null, anyway: string): Promise<boolean> {
  const others = await touchedSince(rev, paths).catch(() => [])
  if (others.length === 0) return plain ? confirm(plain) : true
  return confirm({ title: 'Another chat changed these files', text: plain ? `${plain.text}. ${othersText(others, verb)}` : othersText(others, verb), ok: anyway })
}

async function load(keep: string | null, ticket: number) {
  const base = review.base
  if (!base) return
  const changes = await ipc.reviewChanges(base)
  if (!gate.is(ticket)) return
  review.changes = changes
  touchedSince(base, changes.files.map((f) => f.path))
    .then((o) => {
      if (gate.is(ticket)) review.others = othersByPath(o)
    })
    .catch(() => {})
  const paths = changes.files.map((f) => f.path)
  review.selected = keep && paths.includes(keep) ? keep : (paths[0] ?? null)
  const diff = review.selected ? await ipc.reviewFile(base, review.selected) : null
  if (gate.is(ticket)) review.diff = diff
}

async function run(keep: string | null) {
  const ticket = gate.next()
  review.busy = true
  try {
    await load(keep, ticket)
  } catch (e) {
    if (gate.is(ticket)) review.error = message(e)
  } finally {
    if (gate.is(ticket)) review.busy = false
  }
}

export async function openReview(): Promise<void> {
  reset()
  owner = chats.current
  const base = fallbackBase()
  review.open = true
  review.base = base
  if (!base) return
  await run(null)
}

export function closeReview(): void {
  reset()
}

export async function setBase(sha: string): Promise<void> {
  if (!review.open) return
  usingDefault = sha === fallbackBase()
  review.base = sha
  review.error = null
  await run(null)
}

export async function select(path: string): Promise<void> {
  const base = review.base
  if (!base || !review.open) return
  review.selected = path
  review.error = null
  const ticket = gate.current()
  try {
    const diff = await ipc.reviewFile(base, path)
    if (gate.is(ticket) && review.selected === path) review.diff = diff
  } catch (e) {
    if (gate.is(ticket)) review.error = message(e)
  }
}

export async function refresh(): Promise<void> {
  if (!review.open) return
  if (usingDefault) review.base = fallbackBase()
  if (!review.base) {
    review.changes = null
    review.selected = null
    review.diff = null
    return
  }
  await run(review.selected)
}

export async function discard(path: string, hunk: number | null, dialog?: Dialog): Promise<void> {
  const base = review.base
  if (!base || !review.open) return
  const ticket = gate.current()
  if (!(await ask(base, [path], 'Discarding', dialog ?? null, 'Discard anyway')) || !gate.is(ticket) || review.base !== base) return
  review.busy = true
  try {
    const stamp = review.diff?.path === path ? review.diff.stamp : (await ipc.reviewFile(base, path)).stamp
    if (!gate.is(ticket)) return
    await ipc.reviewDiscard(base, path, hunk, stamp)
    if (!gate.is(ticket)) return
    review.error = null
  } catch (e) {
    if (!gate.is(ticket)) return
    review.error = message(e)
  }
  await run(review.selected)
}

export async function discardAll(dialog: Dialog): Promise<void> {
  const base = review.base
  const files = review.changes?.files ?? []
  if (!base || !review.open) return
  const ticket = gate.current()
  if (!(await ask(base, files.map((f) => f.path), 'Discarding', dialog, 'Discard anyway')) || !gate.is(ticket) || review.base !== base) return
  review.busy = true
  try {
    for (const f of files) {
      const stamp = (await ipc.reviewFile(base, f.path)).stamp
      if (!gate.is(ticket)) return
      await ipc.reviewDiscard(base, f.path, null, stamp)
      if (!gate.is(ticket)) return
    }
    review.error = null
  } catch (e) {
    if (!gate.is(ticket)) return
    review.error = message(e)
  }
  await run(null)
}

export async function commit(message: string): Promise<string> {
  const base = review.base
  const id = chats.current
  if (!base || !id) throw new Error('Nothing to commit')
  const ticket = gate.current()
  const sha = await ipc.reviewCommit(id, base, message)
  if (!gate.is(ticket)) return sha
  const meta = chats.list.find((c) => c.id === id)
  if (meta) meta.reviewBase = sha
  usingDefault = true
  await refresh()
  return sha
}

export async function restoreFrom(checkpoint: string, text: string): Promise<void> {
  const id = chats.current
  if (!id) return
  const { files } = await ipc.reviewChanges(checkpoint)
  if (files.length === 0) {
    toast('Nothing to restore')
    return
  }
  const noun = files.length === 1 ? 'file goes' : 'files go'
  const ticket = gate.current()
  const yes = await ask(
    checkpoint,
    files.map((f) => f.path),
    'Restoring',
    {
      title: 'Restore files?',
      text: `${files.length} ${noun} back to how ${files.length === 1 ? 'it was' : 'they were'} before this message. The conversation stays`,
      ok: 'Restore',
    },
    'Restore anyway',
  )
  if (!yes || !gate.is(ticket) || chats.current !== id) return
  const label = restoreLabel(text)
  const restored = await ipc.chatRestore(id, checkpoint, label)
  if (restored.files === 0) {
    toast('Nothing to restore')
    return
  }
  const count = `${restored.files} ${restored.files === 1 ? 'file' : 'files'}`
  toast(`Restored ${count}`, undefined, {
    label: 'Undo',
    run: () =>
      void ipc
        .chatRestore(id, restored.undo, '')
        .then(() => refresh())
        .catch((e) => toast(String(e))),
  })
  await refresh()
}

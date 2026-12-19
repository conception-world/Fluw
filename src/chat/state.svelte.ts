import { toast } from '../ui/toast.svelte'
import { confirm } from '../ui/confirm.svelte'
import * as ipc from './ipc'
import { project } from '../lib/ipc'
import { frame, setLayout } from '../frame/layout.svelte'
import { revealPane } from '../lib/layout'
import { gitInit, gitReady } from '../review/ipc'
import { empty, reduce } from './reduce'
import { settings } from '../settings/store.svelte'
import { absolutePath } from '../files/fs'
import { baseName } from '../editor/tabs'
import { prepare } from '../agent/auto.svelte'
import { mergeDraft, type Draft, type DraftMode } from './ask'
import type { Attachment, ChatMeta, ChatStatus, Command, Conversation, Model } from './types'

export const chats = $state<{ list: ChatMeta[]; current: string | null; models: Model[]; codexModels: Model[]; codexFor: string | null; commands: Command[] }>({
  list: [],
  current: null,
  models: [],
  codexModels: [],
  codexFor: null,
  commands: [],
})

export const conv = $state<{ value: Conversation; raw: object[]; loading: boolean }>({
  value: empty(),
  raw: [],
  loading: false,
})

const gitKey = project ?? ''

export const git = $state<{ ready: Record<string, boolean>; dismissed: boolean }>({ ready: {}, dismissed: false })

export const gitKnownMissing = (): boolean => git.ready[gitKey] === false

export async function refreshGit(): Promise<void> {
  git.ready[gitKey] = await gitReady()
}

export async function createRepository(): Promise<void> {
  await gitInit()
  git.ready[gitKey] = true
}

export const draft = $state<Draft & { mode: DraftMode }>({ text: '', attachments: [], mode: 'replace' })

export async function ask(part: { text?: string; file?: string }): Promise<void> {
  setLayout(revealPane(frame.layout, 'chat'), { now: true })
  if (!chats.current) await newChat()
  const id = chats.current
  if (!id) return
  const attachments = part.file ? [await ipc.attachmentAdd(id, baseName(part.file), absolutePath(part.file))] : []
  const pending = draft.mode === 'append' ? { text: draft.text, attachments: draft.attachments } : { text: '', attachments: [] }
  const merged = mergeDraft(pending, { text: part.text ?? '', attachments }, 'append')
  draft.mode = 'append'
  draft.text = merged.text
  draft.attachments = merged.attachments
}

type Queued = { text: string; attachments: Attachment[] }
type ChatQueue = { items: Queued[]; paused: boolean }

export const queues = $state<Record<string, ChatQueue>>({})

export function queueOf(id: string): ChatQueue {
  if (!queues[id]) queues[id] = { items: [], paused: false }
  return queues[id]
}

export const shouldQueue = (status: ChatStatus | undefined, q: ChatQueue): boolean =>
  status === 'running' || status === 'waiting' || q.paused || q.items.length > 0

export const dequeueOnIdle = (prev: ChatStatus, next: ChatStatus): boolean =>
  (prev === 'running' || prev === 'waiting') && next === 'idle'

export const pauseOnError = (prev: ChatStatus, next: ChatStatus): boolean => next === 'error' && prev !== 'error'

export function ordered(
  next: number,
  buffer: Map<number, object>,
  event: { seq: number | null; line: object },
): { next: number; apply: object[] } {
  if (event.seq === null) return { next, apply: [event.line] }
  if (event.seq < next) return { next, apply: [] }
  buffer.set(event.seq, event.line)
  const apply: object[] = []
  let line = buffer.get(next)
  while (line !== undefined) {
    buffer.delete(next)
    apply.push(line)
    next++
    line = buffer.get(next)
  }
  return { next, apply }
}

let nextSeq = 0
let buffer = new Map<number, object>()
let subscribed = false

export const currentMeta = (): ChatMeta | null => chats.list.find((c) => c.id === chats.current) ?? null

function applyLine(line: object, withSeq: boolean) {
  reduce(conv.value, line)
  if (withSeq) conv.raw.push(line)
}

const marking = new Set<string>()

export function checkLongChat(): void {
  const meta = currentMeta()
  if (!settings.loaded || !meta || conv.loading || conv.value.warned || marking.has(meta.id)) return
  const tokens = settings.value.warnTokens
  if (meta.contextTokens <= tokens) return
  const id = meta.id
  marking.add(id)
  void ipc
    .chatMarkLong(id, tokens)
    .then((seq) => onLine({ chat: id, seq, line: { type: 'fluw_long_chat', tokens } }))
    .catch(() => {})
    .finally(() => marking.delete(id))
}

function onLine(e: { chat: string; seq: number | null; line: object }) {
  if (e.chat !== chats.current) return
  if (conv.loading && e.seq !== null) {
    buffer.set(e.seq, e.line)
    return
  }
  const r = ordered(nextSeq, buffer, e)
  nextSeq = r.next
  for (const line of r.apply) applyLine(line, e.seq !== null)
}

function onMeta(meta: ChatMeta) {
  const i = chats.list.findIndex((c) => c.id === meta.id)
  const prev = i >= 0 ? chats.list[i].status : meta.status
  if (i >= 0) chats.list[i] = meta
  else chats.list.unshift(meta)
  if (pauseOnError(prev, meta.status)) {
    const q = queueOf(meta.id)
    if (q.items.length) q.paused = true
  }
  if (dequeueOnIdle(prev, meta.status)) void sendNext(meta.id)
  if (meta.id === chats.current) checkLongChat()
  if (meta.id === chats.current && meta.unread && document.hasFocus()) void ipc.chatSeen(meta.id)
}

export function markCurrentSeen() {
  if (currentMeta()?.unread) void ipc.chatSeen(chats.current as string)
}

async function sendNext(id: string) {
  const q = queueOf(id)
  if (q.paused || !q.items.length) return
  const item = q.items.shift() as Queued
  await deliver(id, item)
}

export async function earlierTexts(id: string): Promise<string[]> {
  if (id === chats.current && !conv.loading) return conv.value.items.flatMap((i) => (i.kind === 'user' ? [i.text] : []))
  const c = empty()
  for (const line of await ipc.chatTranscript(id)) reduce(c, line)
  return c.items.flatMap((i) => (i.kind === 'user' ? [i.text] : []))
}

async function deliver(id: string, item: Queued) {
  try {
    const meta = chats.list.find((c) => c.id === id)
    const earlier = await earlierTexts(id)
    const text = meta ? await prepare(meta, item.text, item.attachments.some((a) => a.image), earlier) : item.text
    await ipc.chatSend(id, text, item.attachments.map((a) => a.path))
  } catch (e) {
    toast(`Couldn't send the message: ${e}`)
    const q = queueOf(id)
    q.items.unshift(item)
    q.paused = true
  }
}

export function removeQueued(id: string, index: number) {
  queueOf(id).items.splice(index, 1)
}

export const canSendNow = (status: ChatStatus | undefined): boolean => !!status && status !== 'running' && status !== 'waiting'

export async function resume(id: string): Promise<void> {
  queueOf(id).paused = false
  if (canSendNow(chats.list.find((c) => c.id === id)?.status)) await sendNext(id)
}

export async function loadChats(): Promise<void> {
  const [list, catalog] = await Promise.all([ipc.chatList(), ipc.chatCatalog()])
  chats.list = list
  chats.models = catalog.models
  chats.commands = catalog.commands
  if (!subscribed) {
    subscribed = true
    try {
      await ipc.onChat({
        line: onLine,
        meta: onMeta,
        catalog: (c) => {
          if (c.models) chats.models = c.models
          if (c.commands) chats.commands = c.commands
        },
      })
    } catch (e) {
      subscribed = false
      throw e
    }
  }
}

export async function openChat(id: string, reveal = true): Promise<void> {
  if (reveal) setLayout(revealPane(frame.layout, 'chat'), { now: true })
  chats.current = id
  conv.value = empty()
  conv.raw = []
  conv.loading = true
  nextSeq = 0
  buffer = new Map()
  try {
    const transcript = await ipc.chatTranscript(id)
    if (chats.current !== id) return
    for (const line of transcript) applyLine(line, true)
    nextSeq = transcript.length
    for (const seq of [...buffer.keys()]) if (seq < nextSeq) buffer.delete(seq)
    for (let line = buffer.get(nextSeq); line !== undefined; line = buffer.get(nextSeq)) {
      buffer.delete(nextSeq++)
      applyLine(line, true)
    }
    void ipc.chatSeen(id)
  } finally {
    if (chats.current === id) conv.loading = false
  }
  if (chats.current === id) checkLongChat()
}

export const isUnused = (meta: ChatMeta | null, raw: object[], loading: boolean): meta is ChatMeta =>
  !!meta && !meta.sessionId && meta.status === 'idle' && !raw.length && !loading

export async function newChat(): Promise<void> {
  const current = currentMeta()
  if (isUnused(current, conv.raw, conv.loading)) return openChat(current.id)
  const meta = await ipc.chatCreate()
  chats.list.unshift(meta)
  await openChat(meta.id)
}

export const nextAfterDelete = (ids: string[], index: number): string | null => ids[Math.min(index, ids.length - 1)] ?? null

export async function removeChat(id: string): Promise<void> {
  await ipc.chatDelete(id)
  const i = chats.list.findIndex((c) => c.id === id)
  if (i >= 0) chats.list.splice(i, 1)
  delete queues[id]
  if (chats.current !== id) return
  const next = nextAfterDelete(chats.list.map((c) => c.id), i)
  if (next) await openChat(next, false)
  else {
    chats.current = null
    conv.value = empty()
    conv.raw = []
  }
}

export async function confirmRemove(id: string): Promise<void> {
  if (await confirm({ title: 'Delete this chat?', text: 'The changes the agent made stay in the project', ok: 'Delete' })) await removeChat(id)
}

export async function renameChat(id: string, title: string): Promise<void> {
  const meta = await ipc.chatRename(id, title)
  const i = chats.list.findIndex((c) => c.id === id)
  if (i >= 0) chats.list[i] = meta
}

export async function send(text: string, attachments: Attachment[]): Promise<void> {
  const id = chats.current
  if (!id) return
  const q = queueOf(id)
  const item = { text, attachments }
  if (shouldQueue(chats.list.find((c) => c.id === id)?.status, q)) {
    q.items.push(item)
    return
  }
  await deliver(id, item)
}

export async function initChats(): Promise<void> {
  void refreshGit().catch((e) => toast(String(e)))
  await loadChats()
  if (chats.current && chats.list.some((c) => c.id === chats.current)) return
  if (chats.list.length) await openChat(chats.list[0].id, false)
}

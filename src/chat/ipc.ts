import { invoke } from '@tauri-apps/api/core'
import { inTauri, listenHere, project, sample } from '../lib/ipc'
import type { Attachment, ChatMeta, Command, Model } from './types'
import { CODEX_SAMPLE_ID, SAMPLE_CHATS, SAMPLE_CODEX_CHAT, SAMPLE_CODEX_LINES, SAMPLE_LINES } from './sample'
import { isImageName } from './suggest'

export type ChatLineEvent = { chat: string; seq: number | null; line: object }
export type CatalogEvent = { models?: Model[]; commands?: Command[] }
export type Catalog = { models: Model[]; commands: Command[] }

const proj = project ?? ''
const done = Promise.resolve()

const SAMPLE_CATALOG: Catalog = {
  models: [
    { value: 'opus', displayName: 'Opus 5.5', description: 'Most capable', efforts: ['low', 'medium', 'high'] },
    { value: 'sonnet', displayName: 'Sonnet 5.5', description: 'Balanced', efforts: ['low', 'medium', 'high'] },
    { value: 'haiku', displayName: 'Haiku 5', description: 'Fastest', efforts: [] },
  ],
  commands: [
    { name: 'compact', description: 'Summarize the conversation', hint: '', kind: 'builtin' },
    { name: 'clear', description: 'Start over', hint: '', kind: 'builtin' },
    { name: 'review', description: 'Review the changes', hint: '', kind: 'skill' },
    { name: 'init', description: 'Create project notes', hint: '', kind: 'command' },
  ],
}

const SAMPLE_FILES = ['src/main.ts', 'src/App.svelte', 'src/lib/ipc.ts', 'src/chat/state.svelte.ts', 'package.json', 'README.md']

export const chatList = (): Promise<ChatMeta[]> =>
  inTauri ? invoke('chat_list', { project: proj }) : Promise.resolve([...SAMPLE_CHATS, SAMPLE_CODEX_CHAT])

export const chatCreate = (): Promise<ChatMeta> =>
  inTauri ? invoke('chat_create', { project: proj }) : Promise.resolve({ ...SAMPLE_CHATS[0], id: `c-${Date.now()}`, title: 'New chat', status: 'idle' })

export const chatRename = (id: string, title: string): Promise<ChatMeta> =>
  inTauri
    ? invoke('chat_rename', { project: proj, id, title })
    : Promise.resolve({ ...(SAMPLE_CHATS.find((c) => c.id === id) ?? SAMPLE_CHATS[0]), title })

export const chatDelete = (id: string): Promise<void> =>
  inTauri ? invoke('chat_delete', { project: proj, id }) : done

export const chatTranscript = (id: string): Promise<object[]> =>
  inTauri ? invoke('chat_transcript', { project: proj, id }) : Promise.resolve(sample('chat') === 'empty' ? [] : id === CODEX_SAMPLE_ID ? SAMPLE_CODEX_LINES : SAMPLE_LINES)

export const chatSend = (id: string, text: string, attachments: string[]): Promise<void> =>
  inTauri ? invoke('chat_send', { project: proj, id, text, attachments }) : done

export const chatReply = (
  id: string,
  requestId: string,
  allow: boolean,
  input?: object,
  message?: string,
): Promise<void> =>
  inTauri ? invoke('chat_reply', { project: proj, id, requestId, allow, input, message }) : done

const IMAGE_TYPES: Record<string, string> = { jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp' }
const SAMPLE_HUES = ['#e9b440', '#5bbbe0', '#e46a6a', '#7ccf7a', '#b392f0', '#f08a4b', '#4cc3b5', '#d16bb8']

const sampleImage = (path: string) => {
  const hue = SAMPLE_HUES[(Number(/(\d+)\.\w+$/.exec(path)?.[1]) || 1) - 1] ?? SAMPLE_HUES[0]
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><circle cx="256" cy="256" r="136" fill="${hue}"/><circle cx="256" cy="256" r="96" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="16"/></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

export const presentImage = async (id: string, requestId: string, path: string): Promise<string> => {
  if (!inTauri) return sampleImage(path)
  const b64: string = await invoke('present_file', { project: proj, id, requestId, path })
  return `data:${IMAGE_TYPES[path.split('.').pop()?.toLowerCase() ?? ''] ?? 'image/png'};base64,${b64}`
}

export const presentBytes = (id: string, requestId: string, path: string): Promise<string> =>
  inTauri ? invoke('present_file', { project: proj, id, requestId, path }) : import('../files/sampleGlb').then((m) => m.sampleGlb())

export const presentReply = (id: string, requestId: string, action: 'keep' | 'again', picked?: string, note?: string): Promise<unknown> =>
  inTauri ? invoke('present_reply', { project: proj, id, requestId, action, picked, note }) : done

export const chatStop = (id: string): Promise<void> =>
  inTauri ? invoke('chat_stop', { project: proj, id }) : done

export const chatSet = (id: string, what: string, value: unknown): Promise<ChatMeta> =>
  inTauri
    ? invoke('chat_set', { project: proj, id, what, value })
    : Promise.resolve(SAMPLE_CHATS.find((c) => c.id === id) ?? SAMPLE_CHATS[0])

export const chatUnlockStudio = (id: string, free: boolean): Promise<void> =>
  inTauri ? invoke('chat_unlock_studio', { project: proj, id, free }) : done

export const chatSeen = (id: string): Promise<void> =>
  inTauri ? invoke('chat_seen', { project: proj, id }) : done

export const chatWarm = (id: string): Promise<void> =>
  inTauri ? invoke('chat_warm', { project: proj, id }) : done

export const chatMarkLong = (id: string, tokens: number): Promise<number | null> =>
  inTauri ? invoke('chat_mark_long', { project: proj, id, tokens }) : Promise.resolve(null)

export const chatRemote = (id: string, on: boolean): Promise<void> =>
  inTauri ? invoke('chat_remote', { project: proj, id, on }) : done

export const chatCatalog = (): Promise<Catalog> =>
  inTauri ? invoke('chat_catalog', { project: proj }) : Promise.resolve(SAMPLE_CATALOG)

export const attachmentAdd = (id: string, name: string, path?: string, data?: string): Promise<Attachment> =>
  inTauri
    ? invoke('attachment_add', { project: proj, id, name, path, data })
    : Promise.resolve({ name, path: path ?? name, image: isImageName(name) })

export const projectFiles = (): Promise<string[]> =>
  inTauri ? invoke('project_files', { project: proj }) : Promise.resolve(SAMPLE_FILES)

export const openPath = (path: string): Promise<void> => (inTauri ? invoke('open_path', { project: proj, path }) : done)

export const openUrl = (url: string): Promise<void> => (inTauri ? invoke('open_url', { url }) : done)

export const onToolsOpen = (handler: (path: string, line: number | null) => void): Promise<() => void> =>
  inTauri ? listenHere<{ path: string; line: number | null }>('tools:open', (e) => handler(e.payload.path, e.payload.line)) : Promise.resolve(() => {})

export async function onChat(handlers: {
  line: (e: ChatLineEvent) => void
  meta: (m: ChatMeta) => void
  catalog: (c: CatalogEvent) => void
}): Promise<() => void> {
  if (!inTauri) return () => {}
  const offs = await Promise.all([
    listenHere<ChatLineEvent>('chat:line', (e) => handlers.line(e.payload)),
    listenHere<ChatMeta>('chat:meta', (e) => handlers.meta(e.payload)),
    listenHere<CatalogEvent>('chat:catalog', (e) => handlers.catalog(e.payload)),
  ])
  return () => offs.forEach((off) => off())
}

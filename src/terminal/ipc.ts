import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { inTauri, project } from '../lib/ipc'

const proj = project ?? ''

type Listener = (data: string) => void
const fake = new Map<string, Set<Listener>>()
const fakeLine = new Map<string, string>()
const PROMPT = `PS ${proj.replaceAll('/', '\\') || 'C:\\'}> `

function emitFake(event: string, data: string) {
  fake.get(event)?.forEach((fn) => fn(data))
}

const reply = (line: string) =>
  line.startsWith('echo ') ? `${line.slice(5)}\r\n` : line ? `'${line}' is not recognized.\r\n` : ''

function fakeWrite(id: string, data: string) {
  let out = ''
  let line = fakeLine.get(id) ?? ''
  for (const ch of data) {
    if (ch === '\r') {
      if (line === 'exit') emitFake(`term:exit:${id}`, '')
      out += `\r\n${reply(line)}${PROMPT}`
      line = ''
    } else if (ch === '\x7f') {
      if (line) out += '\b \b'
      line = line.slice(0, -1)
    } else if (ch >= ' ') {
      out += ch
      line += ch
    }
  }
  fakeLine.set(id, line)
  emitFake(`term:data:${id}`, out)
}

function subscribe(event: string, fn: Listener): Promise<UnlistenFn> {
  if (!inTauri) {
    const set = fake.get(event) ?? new Set()
    fake.set(event, set.add(fn))
    return Promise.resolve(() => void set.delete(fn))
  }
  return listen<string | null>(event, (e) => fn(e.payload ?? ''))
}

const decode = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))

export const onTermData = (id: string, fn: (data: Uint8Array | string) => void) =>
  subscribe(`term:data:${id}`, (d) => fn(inTauri ? decode(d) : d))

export const onTermExit = (id: string, fn: () => void) => subscribe(`term:exit:${id}`, () => fn())

export function termOpen(id: string, cols: number, rows: number): Promise<void> {
  if (inTauri) return invoke('term_open', { project: proj, id, cols, rows })
  setTimeout(() => emitFake(`term:data:${id}`, PROMPT), 0)
  return Promise.resolve()
}

export const termWrite = (id: string, data: string): Promise<void> =>
  inTauri ? invoke('term_write', { id, data }) : Promise.resolve(fakeWrite(id, data))

export const termResize = (id: string, cols: number, rows: number): Promise<void> =>
  inTauri ? invoke('term_resize', { id, cols, rows }) : Promise.resolve()

export const termClose = (id: string): Promise<void> =>
  inTauri ? invoke('term_close', { id }) : Promise.resolve()

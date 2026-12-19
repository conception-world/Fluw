import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'

export type Card = {
  id: string
  text: string
  done: boolean
  tags: string[]
  links: string[]
  chat: string | null
  byAgent: boolean
  mark?: string | null
  trail?: string
}
export type Column = { id: string; title: string; cards: Card[]; head: string[]; tail: string[] }
export type Board = { frontmatter: string; columns: Column[]; settings: string; eol: string; finalNewline: boolean }

export type CanvasNode = {
  id: string
  type: 'text' | 'file' | 'link' | 'group'
  x: number
  y: number
  width: number
  height: number
  color?: string
  text?: string
  file?: string
  subpath?: string
  url?: string
  label?: string
  [k: string]: unknown
}
export type CanvasEdge = {
  id: string
  fromNode: string
  toNode: string
  fromSide?: string
  toSide?: string
  toEnd?: string
  label?: string
  [k: string]: unknown
}
export type Canvas = { nodes: CanvasNode[]; edges: CanvasEdge[]; [k: string]: unknown }

export const CHANGED = 'changed on disk'
export const GONE = 'file is gone'

const sampleBoard: Board = { frontmatter: '', columns: [], settings: '', eol: '\n', finalNewline: true }

export const boardRead = (path: string): Promise<Board> =>
  inTauri ? invoke('board_read', { project: project ?? '', path }) : Promise.resolve(sampleBoard)

export const boardWrite = (path: string, board: Board, base: Board): Promise<Board> =>
  inTauri ? invoke('board_write', { project: project ?? '', path, board, base }) : Promise.resolve(board)

export const canvasRead = (path: string): Promise<Canvas> =>
  inTauri ? invoke('canvas_read', { project: project ?? '', path }) : Promise.resolve({ nodes: [], edges: [] })

export const canvasWrite = (path: string, canvas: Canvas, base: Canvas): Promise<void> =>
  inTauri ? invoke('canvas_write', { project: project ?? '', path, canvas, base }) : Promise.resolve()

export type Merged<T> = {
  local: () => T
  read: () => Promise<T>
  same: (a: T, b: T) => boolean
  merge: (base: T, local: T, disk: T) => T
  adopt: (merged: T) => void
  write: (body: T, base: T) => Promise<T>
}

export async function saveMerged<T>(io: Merged<T>, base: T, stale: boolean): Promise<{ base: T; body: T }> {
  for (let tries = 0; ; tries++) {
    if (stale) {
      const disk = await io.read()
      if (!io.same(disk, base)) io.adopt(io.merge(base, io.local(), disk))
      base = disk
    }
    const body = io.local()
    try {
      return { base: await io.write(body, base), body }
    } catch (e) {
      if (String(e) !== CHANGED || tries >= 2) throw e
      stale = true
    }
  }
}

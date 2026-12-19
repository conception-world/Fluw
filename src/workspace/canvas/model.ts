import type { Canvas, CanvasNode } from '../formats'
import { sides, type Point } from './geometry'
import { toggleTask } from '../render/md'

export type Kind = 'text' | 'sticky' | 'image' | 'note' | 'card' | 'board' | 'file' | 'link' | 'group' | 'unknown'

export const IMAGE = /\.(png|jpe?g|gif|webp|bmp|svg)$/i
export const STICKY = '3'

export const SIZES: Record<Exclude<Kind, 'group' | 'unknown'>, [number, number]> = {
  text: [240, 120],
  sticky: [160, 120],
  image: [320, 240],
  note: [280, 160],
  card: [240, 100],
  board: [240, 80],
  file: [240, 80],
  link: [240, 80],
}

export function kindOf(node: CanvasNode): Kind {
  if (node.type === 'group') return 'group'
  if (node.type === 'link') return 'link'
  if (node.type === 'text') return node.color === STICKY ? 'sticky' : 'text'
  if (node.type !== 'file') return 'unknown'
  const file = node.file ?? ''
  if (IMAGE.test(file)) return 'image'
  if (!/\.md$/i.test(file)) return 'file'
  if (node.subpath?.startsWith('#^')) return 'card'
  return file.startsWith('Kanban/') ? 'board' : 'note'
}

export const cardId = (node: CanvasNode) => (node.subpath?.startsWith('#^') ? node.subpath.slice(2) : '')

export const fileName = (file: string) => file.slice(file.lastIndexOf('/') + 1)

export const titleOf = (file: string) => fileName(file).replace(/\.(md|canvas)$/i, '')

export function placeOf(file: string) {
  const cut = file.indexOf('/')
  return cut < 0 ? file : `${file.slice(0, cut)} · ${file.slice(cut + 1)}`
}

export function domain(url: string) {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return url
  }
}

const WIKILINK = /\[\[([^\]|]+)(\|([^\]]+))?\]\]/g

export function cardTitle(text: string) {
  const bare = text.replace(WIKILINK, '').replace(/(^|\s)#[\w/-]+/g, '').replace(/\s+/g, ' ').trim()
  return bare || text.replace(WIKILINK, (_, a, __, b) => b ?? a).replace(/(^|\s)#[\w/-]+/g, '').trim()
}

export const newId = () => crypto.randomUUID().replaceAll('-', '').slice(0, 16)

export function stable(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(stable).join(',')}]`
  if (value && typeof value === 'object')
    return `{${Object.keys(value)
      .filter((k) => (value as Record<string, unknown>)[k] !== undefined)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${stable((value as Record<string, unknown>)[k])}`)
      .join(',')}}`
  return JSON.stringify(value)
}

export function fileNode(file: string, at: Point, subpath?: string, size?: [number, number]): CanvasNode {
  const probe: CanvasNode = { id: newId(), type: 'file', file, x: 0, y: 0, width: 0, height: 0, ...(subpath ? { subpath } : {}) }
  const [width, height] = size ?? SIZES[kindOf(probe) as Exclude<Kind, 'group' | 'unknown'>]
  return { ...probe, x: Math.round(at.x - width / 2), y: Math.round(at.y - height / 2), width, height }
}

export function snapEdges(canvas: Canvas, moved: Set<string>) {
  const byId = new Map(canvas.nodes.map((n) => [n.id, n]))
  for (const edge of canvas.edges) {
    if (!moved.has(edge.fromNode) && !moved.has(edge.toNode)) continue
    const from = byId.get(edge.fromNode)
    const to = byId.get(edge.toNode)
    if (!from || !to) continue
    const [a, b] = sides(from, to)
    edge.fromSide = a
    edge.toSide = b
  }
}

export function removeNodes(canvas: Canvas, ids: Set<string>) {
  canvas.nodes = canvas.nodes.filter((n) => !ids.has(n.id))
  canvas.edges = canvas.edges.filter((e) => !ids.has(e.fromNode) && !ids.has(e.toNode))
}

export function toggleNodeTask(canvas: Canvas, id: string, line: number) {
  const node = canvas.nodes.find((n) => n.id === id)
  if (node?.type !== 'text' || node.text === undefined) return false
  const next = toggleTask(node.text, line)
  if (next === node.text) return false
  node.text = next
  return true
}

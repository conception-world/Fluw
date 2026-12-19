import type { Canvas } from '../formats'
import { stable } from './model'

type Item = { id: string; [k: string]: unknown }

export function mergeList<T extends Item>(base: T[], local: T[], disk: T[]): T[] {
  const was = new Map(base.map((i) => [i.id, stable(i)]))
  const onDisk = new Map(disk.map((i) => [i.id, i]))
  const kept = local.flatMap((item) => {
    const before = was.get(item.id)
    if (before === undefined || before !== stable(item)) return [item]
    const theirs = onDisk.get(item.id)
    return theirs ? [theirs] : []
  })
  const seen = new Set(local.map((i) => i.id))
  return [...kept, ...disk.filter((i) => !seen.has(i.id) && !was.has(i.id))]
}

export function merge(base: Canvas, local: Canvas, disk: Canvas): Canvas {
  const out: Canvas = { nodes: mergeList(base.nodes, local.nodes, disk.nodes), edges: mergeList(base.edges, local.edges, disk.edges) }
  const keys = new Set([...Object.keys(base), ...Object.keys(local), ...Object.keys(disk)].filter((k) => k !== 'nodes' && k !== 'edges'))
  for (const k of keys) {
    const value = stable(local[k]) !== stable(base[k]) ? local[k] : disk[k]
    if (value !== undefined) out[k] = value
  }
  return out
}

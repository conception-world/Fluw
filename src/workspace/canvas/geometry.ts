export type Point = { x: number; y: number }
export type Box = { x: number; y: number; width: number; height: number }
export type View = { x: number; y: number; scale: number }
export type Side = 'top' | 'right' | 'bottom' | 'left'
export type Corner = 'nw' | 'ne' | 'sw' | 'se'

export const MIN_SCALE = 0.25
export const MAX_SCALE = 2
export const MIN_SIZE = 40

const NORMAL: Record<Side, Point> = { top: { x: 0, y: -1 }, right: { x: 1, y: 0 }, bottom: { x: 0, y: 1 }, left: { x: -1, y: 0 } }

export const clampScale = (scale: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale))

export function zoomAt(view: View, scale: number, at: Point): View {
  const next = clampScale(scale)
  const k = next / view.scale
  return { scale: next, x: at.x - (at.x - view.x) * k, y: at.y - (at.y - view.y) * k }
}

export const toWorld = (view: View, p: Point): Point => ({ x: (p.x - view.x) / view.scale, y: (p.y - view.y) / view.scale })

export const contains = (box: Box, p: Point) => p.x >= box.x && p.x <= box.x + box.width && p.y >= box.y && p.y <= box.y + box.height

export const inside = (inner: Box, outer: Box) =>
  inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height

export function anchor(box: Box, side: Side): Point {
  const cx = box.x + box.width / 2
  const cy = box.y + box.height / 2
  if (side === 'top') return { x: cx, y: box.y }
  if (side === 'bottom') return { x: cx, y: box.y + box.height }
  if (side === 'left') return { x: box.x, y: cy }
  return { x: box.x + box.width, y: cy }
}

export function sides(from: Box, to: Box): [Side, Side] {
  const dx = (to.x + to.width / 2 - (from.x + from.width / 2)) / (from.width + to.width)
  const dy = (to.y + to.height / 2 - (from.y + from.height / 2)) / (from.height + to.height)
  if (Math.abs(dx) >= Math.abs(dy)) return dx >= 0 ? ['right', 'left'] : ['left', 'right']
  return dy >= 0 ? ['bottom', 'top'] : ['top', 'bottom']
}

export function nearestSide(box: Box, p: Point): Side {
  const gaps: [Side, number][] = [
    ['top', Math.abs(p.y - box.y)],
    ['bottom', Math.abs(p.y - box.y - box.height)],
    ['left', Math.abs(p.x - box.x)],
    ['right', Math.abs(p.x - box.x - box.width)],
  ]
  return gaps.reduce((a, b) => (b[1] < a[1] ? b : a))[0]
}

const reach = (a: Point, b: Point) => Math.max(40, Math.hypot(b.x - a.x, b.y - a.y) / 2)

function controls(a: Point, as: Side, b: Point, bs: Side | null): [Point, Point] {
  const d = reach(a, b)
  const c1 = { x: a.x + NORMAL[as].x * d, y: a.y + NORMAL[as].y * d }
  const c2 = bs ? { x: b.x + NORMAL[bs].x * d, y: b.y + NORMAL[bs].y * d } : b
  return [c1, c2]
}

export function edgePath(a: Point, as: Side, b: Point, bs: Side | null): string {
  const [c1, c2] = controls(a, as, b, bs)
  return `M${a.x} ${a.y} C${c1.x} ${c1.y} ${c2.x} ${c2.y} ${b.x} ${b.y}`
}

export function midpoint(a: Point, as: Side, b: Point, bs: Side): Point {
  const [c1, c2] = controls(a, as, b, bs)
  return { x: (a.x + 3 * c1.x + 3 * c2.x + b.x) / 8, y: (a.y + 3 * c1.y + 3 * c2.y + b.y) / 8 }
}

export function arrowPath(tip: Point, side: Side, size = 8): string {
  const n = NORMAL[side]
  const back = { x: tip.x + n.x * size, y: tip.y + n.y * size }
  const half = size / 2
  return `M${back.x - n.y * half} ${back.y + n.x * half} L${tip.x} ${tip.y} L${back.x + n.y * half} ${back.y - n.x * half}`
}

export function resize(box: Box, corner: Corner, dx: number, dy: number, min = MIN_SIZE): Box {
  const west = corner === 'nw' || corner === 'sw'
  const north = corner === 'nw' || corner === 'ne'
  const width = Math.max(min, box.width + (west ? -dx : dx))
  const height = Math.max(min, box.height + (north ? -dy : dy))
  return {
    x: west ? box.x + box.width - width : box.x,
    y: north ? box.y + box.height - height : box.y,
    width,
    height,
  }
}

export const rectFrom = (a: Point, b: Point): Box => ({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) })

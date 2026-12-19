import { atEnd } from './view'

export type Spot = { top: number; end: boolean }

const spots = new Map<string, Spot>()

export function remember(id: string, top: number, height: number, full: number) {
  if (height > 0) spots.set(id, { top, end: atEnd(top, height, full) })
}

export const target = (id: string, full: number): number | null => {
  const spot = spots.get(id)
  return spot ? (spot.end ? full : spot.top) : null
}

export const forget = (id: string) => spots.delete(id)

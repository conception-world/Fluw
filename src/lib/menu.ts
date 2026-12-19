export type MenuItem = { label: string; keys?: string; run: () => void; disabled?: boolean; checked?: boolean; hint?: string } | { separator: true }

export const usable = (item: MenuItem): boolean => !('separator' in item) && !item.disabled

export const hasChecks = (items: MenuItem[]): boolean => items.some((i) => !('separator' in i) && i.checked !== undefined)

export function step(items: MenuItem[], from: number, dir: 1 | -1): number {
  const n = items.length
  for (let i = 1; i <= n; i++) {
    const j = (((from + dir * i) % n) + n) % n
    if (usable(items[j])) return j
  }
  return -1
}

export type Align = 'start' | 'end'

export function place(x: number, y: number, w: number, h: number, vw: number, vh: number, pad = 8, align: Align = 'start', anchor = 0): { x: number; y: number } {
  const left = Math.max(pad, Math.min(align === 'end' ? x - w : x, vw - w - pad))
  const top = y + h > vh - pad ? Math.max(pad, y - anchor - h) : y
  return { x: left, y: top }
}

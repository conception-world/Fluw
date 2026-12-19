export const MAX_GROUPS = 3
export const MIN_WIDTH = 0.15
export const MIN_GROUP_PX = 220

export type Group = { id: number; tabs: string[]; active: string | null }
export type Groups = { groups: Group[]; activeGroup: number; widths: number[]; nextId: number }
export type StoredEditor = { groups: { tabs: string[]; active: string | null }[]; activeGroup: number; widths: number[] }

export const newGroups = (): Groups => ({ groups: [], activeGroup: 0, widths: [], nextId: 1 })

export const groupOf = (s: Groups, id: number) => s.groups.find((g) => g.id === id) ?? null

export const activeOf = (s: Groups) => groupOf(s, s.activeGroup)

export const activePath = (s: Groups) => activeOf(s)?.active ?? null

export const pathsOf = (s: Groups) => [...new Set(s.groups.flatMap((g) => g.tabs))]

export const isOpen = (s: Groups, path: string) => s.groups.some((g) => g.tabs.includes(path))

export const canSplit = (s: Groups) => s.groups.length < MAX_GROUPS

function addGroup(s: Groups, at: number): Group {
  const group: Group = { id: s.nextId++, tabs: [], active: null }
  if (!s.groups.length) {
    s.groups.push(group)
    s.widths = [1]
    return s.groups[0]
  }
  const half = s.widths[at] / 2
  s.widths[at] = half
  s.groups.splice(at + 1, 0, group)
  s.widths.splice(at + 1, 0, half)
  return s.groups[at + 1]
}

export function removeGroup(s: Groups, id: number) {
  const at = s.groups.findIndex((g) => g.id === id)
  if (at < 0) return
  const [gone] = s.groups.splice(at, 1)
  const width = s.widths.splice(at, 1)[0]
  if (s.groups.length) s.widths[Math.max(0, at - 1)] += width
  if (s.activeGroup === gone.id) s.activeGroup = (s.groups[Math.min(at, s.groups.length - 1)] ?? { id: 0 }).id
}

export function openIn(s: Groups, path: string, id?: number) {
  const explicit = id !== undefined ? groupOf(s, id) : null
  const base = explicit ?? activeOf(s) ?? addGroup(s, 0)
  const holder = explicit || base.tabs.includes(path) ? base : (s.groups.find((g) => g.tabs.includes(path)) ?? base)
  if (!holder.tabs.includes(path)) holder.tabs.push(path)
  holder.active = path
  s.activeGroup = holder.id
}

export function focus(s: Groups, id: number, path?: string) {
  const group = groupOf(s, id)
  if (!group) return
  s.activeGroup = id
  if (path && group.tabs.includes(path)) group.active = path
}

export function closeTab(s: Groups, id: number, path: string) {
  const group = groupOf(s, id)
  const at = group?.tabs.indexOf(path) ?? -1
  if (!group || at < 0) return
  group.tabs.splice(at, 1)
  if (group.active === path) group.active = group.tabs[Math.min(at, group.tabs.length - 1)] ?? null
  if (!group.tabs.length) removeGroup(s, id)
}

export function dropPath(s: Groups, path: string) {
  for (const group of [...s.groups]) closeTab(s, group.id, path)
}

export function othersOf(s: Groups, id: number, path: string) {
  return groupOf(s, id)?.tabs.filter((p) => p !== path) ?? []
}

export function closeOthers(s: Groups, id: number, path: string) {
  for (const other of othersOf(s, id, path)) closeTab(s, id, other)
  focus(s, id, path)
}

export function closeAll(s: Groups) {
  s.groups = []
  s.widths = []
  s.activeGroup = 0
}

export function unreferenced(s: Groups, closing: { id: number; path: string }[]) {
  const gone = (g: number, p: string) => closing.some((c) => c.id === g && c.path === p)
  return pathsOf(s).filter((p) => !s.groups.some((g) => g.tabs.some((t) => t === p && !gone(g.id, t))))
}

export function moveTab(s: Groups, path: string, from: number, to: number, at?: number) {
  const source = groupOf(s, from)
  const target = groupOf(s, to)
  if (!source || !target || !source.tabs.includes(path)) return
  if (source === target) {
    const i = source.tabs.indexOf(path)
    const rest = source.tabs.filter((t) => t !== path)
    const pos = at === undefined ? rest.length : Math.min(at > i ? at - 1 : at, rest.length)
    rest.splice(Math.max(0, pos), 0, path)
    source.tabs = rest
    source.active = path
    s.activeGroup = to
    return
  }
  const had = target.tabs.includes(path)
  closeTab(s, from, path)
  if (!had) target.tabs.splice(Math.min(at ?? target.tabs.length, target.tabs.length), 0, path)
  target.active = path
  s.activeGroup = to
}

export function splitRight(s: Groups, id: number, path: string, move = false, from = id): number | null {
  const at = s.groups.findIndex((g) => g.id === id)
  if (at < 0 || !canSplit(s) || !groupOf(s, from)?.tabs.includes(path)) return null
  const group = addGroup(s, at)
  group.tabs.push(path)
  group.active = path
  if (move) closeTab(s, from, path)
  s.activeGroup = group.id
  return group.id
}

export const dropRight = (s: Groups, path: string, from: number, target: number) => splitRight(s, target, path, true, from)

export function resize(s: Groups, boundary: number, left: number, min = MIN_WIDTH) {
  if (boundary < 0 || boundary >= s.groups.length - 1) return
  const total = s.widths[boundary] + s.widths[boundary + 1]
  const floor = Math.min(min, total / 2)
  const next = Math.min(total - floor, Math.max(floor, left))
  s.widths[boundary] = next
  s.widths[boundary + 1] = total - next
}

export function serialize(s: Groups): StoredEditor {
  return {
    groups: s.groups.map((g) => ({ tabs: [...g.tabs], active: g.active })),
    activeGroup: Math.max(0, s.groups.findIndex((g) => g.id === s.activeGroup)),
    widths: [...s.widths],
  }
}

export function restore(raw: unknown, exists: (path: string) => boolean): Groups {
  const out = newGroups()
  const stored = (raw ?? {}) as Partial<StoredEditor>
  const list = Array.isArray(stored.groups) ? stored.groups.slice(0, MAX_GROUPS) : []
  const widths: number[] = []
  let activeAt = 0
  list.forEach((g, i) => {
    const tabs = [...new Set(Array.isArray(g?.tabs) ? g.tabs.filter((t): t is string => typeof t === 'string' && exists(t)) : [])]
    if (!tabs.length) return
    if (i === stored.activeGroup) activeAt = out.groups.length
    const width = Number(stored.widths?.[i])
    widths.push(Number.isFinite(width) && width > 0 ? width : 1)
    out.groups.push({ id: out.nextId++, tabs, active: g.active && tabs.includes(g.active) ? g.active : tabs[tabs.length - 1] })
  })
  const sum = widths.reduce((a, b) => a + b, 0)
  out.widths = widths.map((w) => w / sum)
  if (out.widths.length > 1 && out.widths.some((w) => w < MIN_WIDTH)) out.widths = widths.map(() => 1 / widths.length)
  out.activeGroup = out.groups[activeAt]?.id ?? 0
  return out
}

export function openRight(s: Groups, id: number, key: string): number {
  const holder = s.groups.find((g) => g.tabs.includes(key))
  if (holder) {
    focus(s, holder.id, key)
    return holder.id
  }
  const at = s.groups.findIndex((g) => g.id === id)
  if (at < 0) {
    openIn(s, key)
    return s.activeGroup
  }
  const next = s.groups[at + 1]
  if (next) {
    openIn(s, key, next.id)
    return next.id
  }
  if (!canSplit(s)) {
    openIn(s, key, id)
    return id
  }
  const group = addGroup(s, at)
  group.tabs.push(key)
  group.active = key
  s.activeGroup = group.id
  return group.id
}

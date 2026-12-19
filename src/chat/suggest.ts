export type Trigger = { kind: '/' | '@'; query: string; from: number } | null

export function trigger(text: string, caret: number): Trigger {
  const before = text.slice(0, caret)
  const slash = /^\/(\S*)$/.exec(before)
  if (slash) return { kind: '/', query: slash[1], from: 0 }
  const at = /(^|\s)@(\S*)$/.exec(before)
  if (at) return { kind: '@', query: at[2], from: before.length - at[2].length - 1 }
  return null
}

export function filter<T>(items: T[], query: string, key: (t: T) => string, extra?: (t: T) => string): T[] {
  const q = query.toLowerCase()
  const byName = (a: T, b: T) => key(a).localeCompare(key(b))
  const starts: T[] = []
  const contains: T[] = []
  for (const t of items) {
    const k = key(t).toLowerCase()
    if (k.startsWith(q)) starts.push(t)
    else if (k.includes(q) || (extra?.(t) ?? '').toLowerCase().includes(q)) contains.push(t)
  }
  starts.sort(byName)
  if (starts.length >= 50) return starts.slice(0, 50)
  return [...starts, ...contains.sort(byName)].slice(0, 50)
}

export function mentionItems<R extends { name: string; description: string }>(
  roles: R[],
  files: string[],
  query: string,
): { name: string; description: string; role?: boolean }[] {
  const named = filter(roles, query, (r) => r.name, (r) => r.description).map((r) => ({ name: r.name, description: r.description, role: true }))
  const taken = new Set(named.map((r) => r.name))
  const found = filter(files, query, (f) => f)
    .filter((f) => !taken.has(f))
    .map((f) => ({ name: f, description: '' }))
  return [...named, ...found]
}

const MB = 1024 * 1024
export const LIMITS = { image: 5 * MB, file: 50 * MB, count: 10 }
export const IMAGE_TOO_BIG = 'Image over 5 MB'

export const isImageName = (name: string): boolean => /\.(png|jpe?g|gif|webp)$/i.test(name)

export function checkAttachment(name: string, size: number, count: number): string | null {
  if (isImageName(name)) {
    if (size > LIMITS.image) return IMAGE_TOO_BIG
  } else if (size > LIMITS.file) return 'File over 50 MB'
  if (count >= LIMITS.count) return 'Up to 10 attachments per message'
  return null
}

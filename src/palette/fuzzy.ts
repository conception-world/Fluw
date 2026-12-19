export type Hit = { path: string; score: number; indices: number[] }

export function parseQuery(raw: string): { text: string; line: number | null } {
  const m = /^(.*?):(\d+)$/.exec(raw.trim())
  return m ? { text: m[1], line: Number(m[2]) } : { text: raw.trim(), line: null }
}

function subsequence(query: string, text: string, from: number): { score: number; indices: number[] } | null {
  const q = query.toLowerCase()
  const t = text.toLowerCase()
  const at = t.indexOf(q, from)
  if (at >= 0) return { score: 10 * q.length + 20 - Math.min(at - from, 20), indices: Array.from({ length: q.length }, (_, i) => at + i) }
  const indices: number[] = []
  let score = 0
  let pos = from
  for (const ch of q) {
    const i = t.indexOf(ch, pos)
    if (i < 0) return null
    const boundary = i === from || /[\\/._\- ]/.test(t[i - 1])
    score += 1 + (indices.length && i === indices[indices.length - 1] + 1 ? 5 : 0) + (boundary ? 3 : 0)
    indices.push(i)
    pos = i + 1
  }
  return { score, indices }
}

export function fuzzy(query: string, text: string, nameStart = 0): { score: number; indices: number[] } | null {
  if (!query) return { score: 0, indices: [] }
  const inName = subsequence(query, text, nameStart)
  if (inName) return { score: inName.score + 100, indices: inName.indices }
  const whole = subsequence(query, text, 0)
  return whole && { score: whole.score - Math.floor(text.length / 8), indices: whole.indices }
}

export function filterFiles(query: string, files: string[], limit = 50): Hit[] {
  const hits: Hit[] = []
  for (const path of files) {
    const m = fuzzy(query, path, path.lastIndexOf('/') + 1)
    if (m) hits.push({ path, ...m })
  }
  return hits.sort((a, b) => b.score - a.score || a.path.length - b.path.length || a.path.localeCompare(b.path)).slice(0, limit)
}

export function filterBy<T>(query: string, items: T[], label: (item: T) => string, limit = 50): { item: T; indices: number[] }[] {
  const out: { item: T; score: number; indices: number[] }[] = []
  for (const item of items) {
    const m = fuzzy(query, label(item))
    if (m) out.push({ item, ...m })
  }
  return out.sort((a, b) => b.score - a.score).slice(0, limit)
}

export function matchNames<T extends { name: string }>(text: string, items: T[], limit = 50): { hits: { item: T; indices: number[] }[]; create: boolean } {
  const want = text.trim()
  return { hits: filterBy(want, items, (i) => i.name, limit), create: !!want && !items.some((i) => i.name.toLowerCase() === want.toLowerCase()) }
}

export function parts(name: string, hit: number[]): { text: string; on: boolean }[] {
  const marks = new Set(hit)
  const out: { text: string; on: boolean }[] = []
  for (let i = 0; i < name.length; i++) {
    const on = marks.has(i)
    if (out.length && out[out.length - 1].on === on) out[out.length - 1].text += name[i]
    else out.push({ text: name[i], on })
  }
  return out
}

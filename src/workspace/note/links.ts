import type { IndexNote } from '../types'

export function linkParts(inner: string) {
  const bar = inner.indexOf('|')
  const target = (bar < 0 ? inner : inner.slice(0, bar)).replace(/\\+$/, '').trim()
  const alias = bar < 0 ? '' : inner.slice(bar + 1).trim()
  return { target: target.replace(/#.*$/, ''), label: alias || target }
}

const FILE_EXT = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'ico', 'avif', 'mp4', 'webm', 'mov', 'mkv', 'avi', 'mp3', 'wav', 'ogg', 'flac', 'm4a', 'glb', 'gltf', 'fbx', 'obj', 'blend', 'pdf', 'docx', 'xlsx', 'pptx', 'txt', 'csv', 'json', 'lua', 'luau', 'ts', 'js', 'py', 'rs', 'toml', 'yaml', 'yml', 'canvas', 'rbxm', 'rbxl', 'rbxmx', 'rbxlx', 'psd', 'tga', 'tif', 'tiff', 'doc', 'xls', 'ppt', 'odt', 'rtf', 'xml', 'html', 'htm', 'css', 'scss', 'tsx', 'jsx', 'svelte', 'vue', 'mjs', 'cjs', 'sh', 'ps1', 'bat', 'c', 'cpp', 'h', 'cs', 'go', 'java', 'rb', 'php', 'sql', 'ini', 'cfg', 'env', 'lock', 'log', 'zip', 'rar', '7z', 'tar', 'gz'])

export const isFileTarget = (target: string) => FILE_EXT.has(/\.([A-Za-z0-9]+)$/.exec(target.trim())?.[1].toLowerCase() ?? '')
export const isNoteTarget = (target: string) => !!target.trim() && !isFileTarget(target)

export type Place = { tool: string; dir: string }

export function placeOf(rel: string): Place {
  const parts = rel.split('/')
  return { tool: parts.slice(0, 2).join('/'), dir: parts.slice(0, -1).join('/') }
}

const clean = (p: string) => p.split('/').filter((s) => s && s !== '.').join('/')

export function candidates(target: string, at: Place): string[] {
  const t = clean(target.replace(/\\/g, '/'))
  const file = /\.md$/i.test(t) || isFileTarget(t) ? t : `${t}.md`
  const list = file.includes('/') ? [`${at.tool}/${file}`, `Workspace/${file}`, `${at.dir}/${file}`] : [`${at.dir}/${file}`, `${at.tool}/attachments/${file}`, `${at.tool}/${file}`]
  return [...new Set(list)]
}

export function byName(target: string, paths: string[]): string | null {
  const t = clean(target.replace(/\\/g, '/')).toLowerCase()
  if (!t) return null
  for (const want of /\.md$/.test(t) ? [t] : [t, `${t}.md`]) {
    const hit = paths.find((p) => p.toLowerCase() === want || p.toLowerCase().endsWith(`/${want}`))
    if (hit) return hit
  }
  return null
}

export async function locate(target: string, at: Place, read: (p: string) => Promise<unknown>, list: () => Promise<string[]>, index?: { from: string; files: string[] }): Promise<string | null> {
  const known = index && resolveLink(target, index.from, index.files)
  if (known) return `Workspace/${known}`
  for (const p of candidates(target, at)) {
    try {
      await read(p)
      return p
    } catch {}
  }
  const named = byName(target, await list().catch(() => []))
  return named ? `Workspace/${named}` : null
}

const EXT: Record<string, string> = { 'image/jpeg': 'jpg', 'image/gif': 'gif', 'image/webp': 'webp', 'image/svg+xml': 'svg', 'image/bmp': 'bmp' }

export const imageExt = (type: string) => EXT[type] ?? 'png'

export function nextAttachment(note: string, taken: string[], ext = 'png'): string {
  const base = note.replace(/\.md$/i, '').replace(/[\\/:*?"<>|#^[\]]/g, '-')
  const names = new Set(taken.map((n) => n.toLowerCase()))
  let n = 1
  while (names.has(`${base}-${n}.${ext}`.toLowerCase())) n++
  return `${base}-${n}.${ext}`
}

type Lookup = { exact: Map<string, string>; byName: Map<string, string[]> }

const lookups = new WeakMap<string[], Lookup>()

function lookup(paths: string[]): Lookup {
  let found = lookups.get(paths)
  if (found) return found
  found = { exact: new Map(), byName: new Map() }
  for (const p of paths) {
    const low = p.toLowerCase()
    found.exact.set(low, p)
    const name = low.slice(low.lastIndexOf('/') + 1)
    const list = found.byName.get(name)
    if (list) list.push(p)
    else found.byName.set(name, [p])
  }
  lookups.set(paths, found)
  return found
}

function normalize(path: string): string | null {
  const out: string[] = []
  for (const part of path.split('/')) {
    if (!part || part === '.') continue
    if (part !== '..') out.push(part)
    else if (!out.pop()) return null
  }
  return out.join('/')
}

const fileOf = (p: string) => p.slice(p.lastIndexOf('/') + 1)

export function resolveLink(target: string, from: string, paths: string[]): string | null {
  const t = target.trim().replace(/\\/g, '/').replace(/^\/+/, '').toLowerCase()
  if (!t) return null
  const { exact, byName } = lookup(paths)
  const root = from.split('/')[0].toLowerCase()
  const dir = from.includes('/') ? from.slice(0, from.lastIndexOf('/')).toLowerCase() : root
  const wants = [t, `${t}.md`]
  for (const base of [root, dir])
    for (const w of wants) {
      const hit = exact.get(normalize(`${base}/${w}`) ?? '')
      if (hit) return hit
    }
  const near = dir.split('/')
  const shared = (p: string) => {
    const parts = p.toLowerCase().split('/')
    let n = 0
    while (n < near.length && parts[n] === near[n]) n++
    return n
  }
  const found = wants.flatMap((w) => (byName.get(fileOf(w)) ?? []).filter((p) => p.toLowerCase().startsWith(`${root}/`) && p.toLowerCase().endsWith(`/${w}`)))
  found.sort((a, b) => shared(b) - shared(a) || a.length - b.length || (a < b ? -1 : a > b ? 1 : 0))
  return found[0] ?? null
}

export function linkText(path: string, paths: string[]): string {
  const file = fileOf(path).toLowerCase()
  const unique = paths.filter((p) => fileOf(p).toLowerCase() === file).length <= 1
  return (unique ? fileOf(path) : path.slice(path.indexOf('/') + 1)).replace(/\.md$/i, '')
}

export const backlinks = (index: IndexNote[], path: string, paths = index.map((n) => n.path)): { from: string; line: number }[] =>
  index.flatMap((n) => n.links.filter((l) => resolveLink(l.target, n.path, paths) === path).map((l) => ({ from: n.path, line: l.line })))

export const outgoing = (index: IndexNote[], path: string, paths = index.map((n) => n.path)): { target: string; resolved: string | null }[] =>
  (index.find((n) => n.path === path)?.links ?? []).map((l) => ({ target: l.target, resolved: resolveLink(l.target, path, paths) }))

const LINE_MARK = /^\s*(?:>\s*)*(?:[-*+]\s+(?:\[.\]\s+)?|\d+[.)]\s+|#{1,6}\s+)?/
const WIKI = /!?\[\[([^[\]\n]+?)\]\]/g

export const plainLine = (line: string) => line.replace(LINE_MARK, '').replace(WIKI, (_, inner: string) => linkParts(inner).label).trim()

export function snippet(line: string, self: (target: string) => boolean): { text: string; on: boolean }[] {
  const text = line.replace(LINE_MARK, '').trimEnd()
  const out: { text: string; on: boolean }[] = []
  let last = 0
  for (const m of text.matchAll(WIKI)) {
    out.push({ text: text.slice(last, m.index), on: false })
    const { target, label } = linkParts(m[1])
    out.push({ text: label, on: self(target) })
    last = m.index + m[0].length
  }
  out.push({ text: text.slice(last), on: false })
  return out.filter((p) => p.text)
}

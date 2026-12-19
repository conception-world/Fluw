export type TabKind = 'text' | 'preview' | 'model' | 'diff' | 'note' | 'board' | 'canvas'

const PREFIXES: Record<Exclude<TabKind, 'text'>, string> = { preview: 'preview:', model: 'model:', diff: 'diff:', note: 'note:', board: 'board:', canvas: 'canvas:' }
const LABELS: Record<Exclude<TabKind, 'text'>, string> = { preview: 'Preview', model: '', diff: '', note: '', board: '', canvas: '' }

export const SPACE_KINDS: TabKind[] = ['note', 'board', 'canvas']

const nonText = Object.keys(PREFIXES) as Exclude<TabKind, 'text'>[]

export const tabKind = (key: string): TabKind => nonText.find((k) => key.startsWith(PREFIXES[k])) ?? 'text'

export const showsReadOnly = (key: string) => !['diff', 'model'].includes(tabKind(key))

export const tabKey = (kind: TabKind, path: string) => (kind === 'text' ? path : PREFIXES[kind] + path)

export type DiffScope = 'working' | 'staged' | (string & {})

export const diffKey = (scope: DiffScope, path: string) => `${PREFIXES.diff}${scope}:${path}`

export function parseDiffKey(key: string): { scope: DiffScope; path: string } | null {
  if (!key.startsWith(PREFIXES.diff)) return null
  const rest = key.slice(PREFIXES.diff.length)
  const cut = rest.indexOf(':')
  return cut > 0 && cut < rest.length - 1 ? { scope: rest.slice(0, cut), path: rest.slice(cut + 1) } : null
}

export const isLiveDiff = (key: string) => {
  const scope = parseDiffKey(key)?.scope
  return scope === 'working' || scope === 'staged'
}

export const tabSource = (key: string) => {
  const kind = tabKind(key)
  if (kind === 'diff') return parseDiffKey(key)?.path ?? key
  return kind === 'text' ? key : key.slice(PREFIXES[kind].length)
}

export const baseName = (path: string) => path.slice(path.lastIndexOf('/') + 1)

export const tabLabel = (key: string) => {
  const kind = tabKind(key)
  if (kind === 'text') return baseName(key)
  if (kind === 'diff') {
    const d = parseDiffKey(key)
    if (!d) return key
    const where = d.scope === 'working' ? 'Working tree' : d.scope === 'staged' ? 'Staged' : d.scope.slice(0, 7)
    return `${baseName(d.path)} (${where})`
  }
  if (SPACE_KINDS.includes(kind)) return baseName(tabSource(key)).replace(/\.(md|canvas)$/i, '')
  return `${LABELS[kind]} ${baseName(tabSource(key))}`.trimStart()
}

export const isMarkdown = (path: string) => /\.(md|markdown)$/i.test(path)

export const isModelFile = (path: string) => /\.(glb|gltf|fbx|obj)$/i.test(path)

const slash = (path: string) => path.replaceAll('\\', '/')

export function underRoot(path: string, root: string): string | null {
  const base = `${slash(root).replace(/\/+$/, '')}/`
  const full = slash(path)
  return base.length > 1 && full.toLowerCase().startsWith(base.toLowerCase()) ? full.slice(base.length) : null
}

export const joinRoot = (root: string, rel: string) => `${slash(root).replace(/\/+$/, '')}/${rel}`

export function spaceKey(path: string, root: string): string | null {
  if (!root) return null
  const rel = underRoot(path, root) ?? (/^([a-z]:)?[\\/]/i.test(path) ? null : slash(path))
  const [top, tool, ...rest] = rel?.split('/') ?? []
  if (!rel || top !== 'Workspace' || !rest.length) return null
  const abs = joinRoot(root, rel)
  if (/\.canvas$/i.test(rel)) return tabKey('canvas', abs)
  if (!isMarkdown(rel)) return null
  if (tool === 'Vault' || tool === 'Notes') return tabKey('note', abs)
  return tool === 'Kanban' ? tabKey('board', abs) : null
}

export function projectPath(key: string, root: string): string {
  const source = tabSource(key)
  return SPACE_KINDS.includes(tabKind(key)) ? (underRoot(source, root) ?? source) : source
}

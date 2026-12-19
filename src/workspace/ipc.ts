import { invoke } from '@tauri-apps/api/core'
import { inTauri, listenHere, project, sample } from '../lib/ipc'
import { fsReadText } from '../files/fs'
import { TOOLS, type Hit, type IndexNote, type Renamed, type SpaceInfo, type SpaceItem, type Tool } from './types'

const proj = project ?? ''
const DAY = 86_400_000
const FOLDERS: Record<Tool, string> = { vault: 'Vault', notes: 'Notes', kanban: 'Kanban', canvas: 'Canvas' }

const item = (tool: Tool, path: string, ago: number, dir = false): SpaceItem => ({ tool, path, name: path.slice(path.lastIndexOf('/') + 1), dir, modified: Date.now() - ago * DAY })

const preview = {
  on: sample('space') !== 'none',
  tools: { vault: true, notes: true, kanban: true, canvas: sample('space') !== 'some' } as Record<Tool, boolean>,
  items: [
    item('vault', 'Vault/Lore', 9, true),
    item('vault', 'Vault/Lore/Heroes.md', 9),
    item('vault', 'Vault/Lore/Islands.md', 12),
    item('vault', 'Vault/References', 2, true),
    item('vault', 'Vault/References/egg-odds.png', 4),
    item('vault', 'Vault/References/shop-reference.png', 2),
    item('vault', 'Vault/Economy', 3, true),
    item('vault', 'Vault/Economy/Shop prices.md', 3),
    item('vault', 'Vault/Lore/Rebirth shrine.md', 5),
    item('vault', 'Vault/Ideas.md', 1),
    item('vault', 'Vault/Rebirth flow.md', 0),
    item('vault', 'Vault/Shop UI.md', 2),
    item('notes', 'Notes/Shop UI.md', 0),
    item('notes', 'Notes/Rebirth flow.md', 3),
    item('notes', 'Notes/Launch checklist.md', 7),
    item('notes', 'Notes/Rebalance notes.md', 8),
    item('kanban', 'Kanban/Update 3.md', 0),
    item('kanban', 'Kanban/Bugs.md', 2),
    item('canvas', 'Canvas/Shop flow.canvas', 1),
  ],
}

const previewInfo = (): SpaceInfo => ({
  root: preview.on ? `${proj.replaceAll('\\', '/')}/Workspace` : null,
  tools: Object.fromEntries(TOOLS.map((t) => [t, preview.on && preview.tools[t]])) as Record<Tool, boolean>,
})

export const spaceInfo = (): Promise<SpaceInfo> => (inTauri ? invoke('space_info', { project: proj }) : Promise.resolve(previewInfo()))

export function spaceCreate(tools: Tool[]): Promise<SpaceInfo> {
  if (inTauri) return invoke('space_create', { project: proj, tools })
  const was = preview.on
  preview.on = true
  for (const t of TOOLS) preview.tools[t] = (was && preview.tools[t]) || tools.includes(t)
  return Promise.resolve(previewInfo())
}

export const spaceList = (tool: Tool): Promise<SpaceItem[]> =>
  inTauri ? invoke('space_list', { project: proj, tool }) : Promise.resolve(preview.items.filter((i) => i.tool === tool))

export function spaceNew(tool: Tool, name: string, dir: boolean): Promise<string> {
  if (inTauri) return invoke('space_new', { project: proj, tool, name, dir })
  const path = `${FOLDERS[tool]}/${name}${dir ? '' : tool === 'canvas' ? '.canvas' : '.md'}`
  preview.items.unshift(item(tool, path, 0, dir))
  return Promise.resolve(path)
}

function previewMove(path: string, next: string): Renamed {
  for (const i of preview.items) {
    if (i.path !== path && !i.path.startsWith(`${path}/`)) continue
    i.path = next + i.path.slice(path.length)
    i.name = i.path.slice(i.path.lastIndexOf('/') + 1)
  }
  return { path: next, links: 0, failed: [] }
}

export function spaceRename(path: string, name: string): Promise<Renamed> {
  if (inTauri) return invoke('space_rename', { project: proj, path, name })
  const hit = preview.items.find((i) => i.path === path)
  const ext = hit && !hit.dir && /\.[^.]+$/.exec(hit.name)?.[0]
  return Promise.resolve(previewMove(path, `${path.slice(0, path.lastIndexOf('/') + 1)}${name}${ext && !name.endsWith(ext) ? ext : ''}`))
}

export function spaceNewAt(path: string): Promise<string> {
  if (inTauri) return invoke('space_new_at', { project: proj, path })
  const file = /\.md$/i.test(path) ? path : `${path}.md`
  preview.items.push(item(path.startsWith('Notes/') ? 'notes' : 'vault', file, 0))
  return Promise.resolve(file)
}

export const spaceMove = (path: string, dir: string): Promise<Renamed> =>
  inTauri ? invoke('space_move', { project: proj, path, dir }) : Promise.resolve(previewMove(path, `${dir}/${path.slice(path.lastIndexOf('/') + 1)}`))

const previewTexts = (tool: Tool) =>
  Promise.all(preview.items.filter((i) => i.tool === tool && !i.dir && i.name.endsWith('.md')).map(async (i) => ({ i, lines: (await fsReadText(`Workspace/${i.path}`)).split('\n') })))

const previewNotes = async (tool: Tool): Promise<IndexNote[]> =>
  (await previewTexts(tool)).map(({ i, lines }) => ({
    path: i.path,
    name: i.name.slice(0, -3),
    links: lines.flatMap((l, n) => [...l.matchAll(/(!?)\[\[([^[\]|#\n]+)[^[\]\n]*\]\]/g)].map((m) => ({ target: m[2].trim(), line: n + 1, embed: !!m[1] }))),
    tags: [],
  }))

export const spaceIndex = (tool: Tool): Promise<IndexNote[]> => (inTauri ? invoke('space_index', { project: proj, tool }) : previewNotes(tool))

async function previewSearch(tool: Tool, query: string): Promise<Hit[]> {
  const q = query.trim().toLowerCase()
  if (!q) return []
  return (await previewTexts(tool)).flatMap(({ i, lines }) => lines.flatMap((l, n) => (l.toLowerCase().includes(q) ? [{ path: i.path, line: n + 1, text: l.trim() }] : [])))
}

export const spaceSearch = (tool: Tool, query: string): Promise<Hit[]> => (inTauri ? invoke('space_search', { project: proj, tool, query }) : previewSearch(tool, query))

export function spaceTrash(path: string): Promise<void> {
  if (inTauri) return invoke('space_trash', { project: proj, path })
  preview.items = preview.items.filter((i) => i.path !== path && !i.path.startsWith(`${path}/`))
  return Promise.resolve()
}

export const onSpaceChanged = (handler: (tool: Tool) => void): Promise<() => void> =>
  inTauri ? listenHere<{ tool: Tool }>('space:changed', (e) => handler(e.payload.tool)) : Promise.resolve(() => {})

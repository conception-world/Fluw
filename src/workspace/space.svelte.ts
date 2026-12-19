import { Book, FileText, SquareKanban, Workflow } from '@lucide/svelte'
import type { IconComponent } from '../ui/types'
import { toast } from '../ui/toast.svelte'
import { showSide } from '../frame/layout.svelte'
import { onSpaceChanged, spaceCreate, spaceInfo, spaceList } from './ipc'
import { TOOLS, type Hit, type SpaceInfo, type SpaceItem, type Tool } from './types'

export const TOOL_META: Record<Tool, { label: string; icon: IconComponent; blurb: string; hint: string }> = {
  vault: { label: 'Vault', icon: Book, blurb: 'Obsidian vault: references, lore, linked notes. Opens in Obsidian too', hint: '.obsidian, notes' },
  notes: { label: 'Notes', icon: FileText, blurb: 'Pages with a visual editor, checklists, tables and images', hint: 'pages' },
  kanban: { label: 'Kanban', icon: SquareKanban, blurb: 'Boards with columns and cards, like Trello', hint: 'boards' },
  canvas: { label: 'Canvas', icon: Workflow, blurb: 'Free board for images, notes and links, like Miro', hint: 'boards' },
}

export const space = $state<{ info: SpaceInfo | null; items: Record<Tool, SpaceItem[]>; open: Record<string, boolean>; renameAsk: string | null; searchAsk: string | null }>({
  info: null,
  items: { vault: [], notes: [], kanban: [], canvas: [] },
  open: {},
  renameAsk: null,
  searchAsk: null,
})

const fail = (e: unknown) => toast(String(e))

async function loadTool(tool: Tool) {
  space.items[tool] = space.info?.tools[tool] ? await spaceList(tool) : []
}

export async function loadSpace(tools: Tool[] = TOOLS) {
  space.info = await spaceInfo()
  await Promise.all(tools.map(loadTool))
}

export async function createSpace(tools: Tool[]) {
  space.info = await spaceCreate(tools)
  await Promise.all(tools.map(loadTool))
}

export function watchSpace(): () => void {
  void loadSpace().catch(fail)
  const off = onSpaceChanged((tool) => void loadSpace([tool]).catch(fail))
  return () => void off.then((f) => f())
}

export function searchVault(query = '') {
  if (!space.info?.tools.vault) return
  space.searchAsk = query
  showSide('work')
}

export const canSearchContent = (query: string) => query.trim().length >= 2 && !!space.info?.tools.vault

export const needsSetup = () => !!space.info && !space.info.root

export const shownName = (item: SpaceItem) => (item.dir ? item.name : item.name.replace(/\.(md|canvas)$/i, ''))

export const fileCount = (items: SpaceItem[]) => items.filter((i) => !i.dir).length

export type Row = { item: SpaceItem; depth: number }

export function visibleRows(items: SpaceItem[], open: Record<string, boolean>, query = ''): Row[] {
  const q = query.trim().toLowerCase()
  if (q) return items.filter((i) => !i.dir && shownName(i).toLowerCase().includes(q)).map((item) => ({ item, depth: 0 }))
  return items
    .map((item) => ({ item, parts: item.path.split('/') }))
    .filter(({ parts }) => parts.slice(2).every((_, i) => open[parts.slice(0, i + 2).join('/')]))
    .map(({ item, parts }) => ({ item, depth: parts.length - 2 }))
}

export function dayLabel(ms: number, now = new Date()): string {
  const d = new Date(ms)
  if (d.toDateString() === now.toDateString()) return 'today'
  return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
}

export function groupHits(named: string[], hits: Hit[]): { path: string; hits: Hit[] }[] {
  const groups = new Map<string, Hit[]>(named.map((p) => [p, []]))
  for (const h of hits) {
    const g = groups.get(h.path)
    if (g) g.push(h)
    else groups.set(h.path, [h])
  }
  return [...groups].map(([path, hits]) => ({ path, hits }))
}

export function highlight(text: string, term: string): { text: string; on: boolean }[] {
  const t = term.trim().toLowerCase()
  const out: { text: string; on: boolean }[] = []
  const low = text.toLowerCase()
  let i = 0
  for (let j = t ? low.indexOf(t) : -1; j >= 0; j = low.indexOf(t, j + t.length)) {
    if (j > i) out.push({ text: text.slice(i, j), on: false })
    out.push({ text: text.slice(j, j + t.length), on: true })
    i = j + t.length
  }
  if (i < text.length) out.push({ text: text.slice(i), on: false })
  return out
}

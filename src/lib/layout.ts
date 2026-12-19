import { restore, serialize, type StoredEditor } from '../editor/groups'

export type View = 'chats' | 'files' | 'search' | 'git' | 'night' | 'work'
export type Pane = 'open' | 'min' | 'closed'
export type PaneKey = 'chat' | 'editorPane'
export type Layout = { side: boolean; sideWidth: number; panel: boolean; panelHeight: number; panelMin: boolean; view: View; editorShare: number; editor: StoredEditor | null; chat: Pane; editorPane: Pane }

export const VIEW_IDS: View[] = ['chats', 'files', 'search', 'git', 'night', 'work']
export const DEFAULT_LAYOUT: Layout = { side: true, sideWidth: 264, panel: false, panelHeight: 240, panelMin: false, view: 'chats', editorShare: 0.55, editor: null, chat: 'open', editorPane: 'open' }
export const SIDE_MIN = 200
export const SIDE_MAX = 480
export const PANEL_MIN = 120
export const EDITOR_SHARE_MIN = 0.25
export const EDITOR_SHARE_MAX = 0.75
export const GAP = 6
export const RAIL = 44
export const TITLE = 40
export const STRIP = 28
export const SIDE_DOCK_AT = 1100
export const SIDE_SHARE_MAX = 0.4
export const CHAT_MIN = 420
export const EDITOR_MIN = 360
export const ROW_MIN = 240

export type Focus = 'editor' | 'chat'
export type Mode = 'docked' | 'overlay' | 'strip' | 'hidden'
export type Effective = {
  side: { mode: Mode; width: number; max: number }
  editor: { mode: Mode; width: number }
  chat: { mode: Mode; width: number }
  panel: { mode: Mode; height: number; max: number }
  row: number
}

const clamp = (value: number, min: number, max: number) => Math.round(Math.min(max, Math.max(min, value)))
export const clampShare = (value: number) => (Number.isFinite(value) ? Math.min(EDITOR_SHARE_MAX, Math.max(EDITOR_SHARE_MIN, value)) : DEFAULT_LAYOUT.editorShare)

const paneMode = (p: Pane): Mode => (p === 'open' ? 'docked' : p === 'min' ? 'strip' : 'hidden')

export function effectiveLayout(layout: Layout, size: { width: number; height: number }, focus: Focus): Effective {
  const sideMax = Math.max(SIDE_MIN, Math.min(SIDE_MAX, Math.floor(size.width * SIDE_SHARE_MAX)))
  const sideWidth = clamp(layout.sideWidth, SIDE_MIN, sideMax)
  let editor = paneMode(layout.editorPane)
  let chat = paneMode(layout.chat)
  const strips = () => [editor, chat].filter((m) => m === 'strip').length * (STRIP + GAP)
  const open = size.width - 2 * GAP - RAIL - GAP
  const fits = editor !== 'docked' || chat !== 'docked' || open - sideWidth - GAP >= EDITOR_MIN + GAP + CHAT_MIN
  const sideMode: Mode = size.width < SIDE_DOCK_AT || !fits ? 'overlay' : layout.side ? 'docked' : 'hidden'
  const room = sideMode === 'docked' && editor === 'docked' && chat === 'docked' ? Math.max(SIDE_MIN, open - GAP - (EDITOR_MIN + GAP + CHAT_MIN)) : sideMax
  const side = { mode: sideMode, width: sideWidth, max: Math.min(sideMax, room) }
  const row = Math.max(0, open - (sideMode === 'docked' ? sideWidth + GAP : 0))

  if (editor === 'docked' && chat === 'docked' && row - strips() < EDITOR_MIN + GAP + CHAT_MIN) {
    if (focus === 'editor') chat = 'strip'
    else editor = 'strip'
  }
  const free = row - strips()
  const both = editor === 'docked' && chat === 'docked'
  const editorWidth = both ? clamp(layout.editorShare * free, EDITOR_MIN, free - GAP - CHAT_MIN) : editor === 'docked' ? free : editor === 'strip' ? STRIP : 0
  const chatWidth = both ? free - GAP - editorWidth : chat === 'docked' ? free : chat === 'strip' ? STRIP : 0

  const work = Math.max(0, size.height - TITLE - GAP)
  const panelMax = work - GAP - ROW_MIN
  const panelMode: Mode = !layout.panel ? 'hidden' : layout.panelMin || panelMax < PANEL_MIN ? 'strip' : 'docked'
  const panelHeight = panelMode === 'docked' ? clamp(layout.panelHeight, PANEL_MIN, panelMax) : panelMode === 'strip' ? STRIP : 0

  return {
    side,
    editor: { mode: editor, width: editorWidth },
    chat: { mode: chat, width: chatWidth },
    panel: { mode: panelMode, height: panelHeight, max: Math.max(PANEL_MIN, panelMax) },
    row: free,
  }
}

const PANES: Pane[] = ['open', 'min', 'closed']
const pane = (value: unknown): Pane => (PANES.includes(value as Pane) ? (value as Pane) : 'open')

export const togglePane = (layout: Layout, key: PaneKey): Layout => ({ ...layout, [key]: layout[key] === 'open' ? 'closed' : 'open' })
export const minimizePane = (layout: Layout, key: PaneKey): Layout => ({ ...layout, [key]: layout[key] === 'min' ? 'open' : 'min' })
export const closePane = (layout: Layout, key: PaneKey): Layout => ({ ...layout, [key]: 'closed' })
export const revealPane = (layout: Layout, key: PaneKey): Layout => (layout[key] === 'open' ? layout : { ...layout, [key]: 'open' })
export const showPanel = (layout: Layout): Layout => ({ ...layout, panel: true, panelMin: false })
export const togglePanel = (layout: Layout): Layout => (layout.panel && !layout.panelMin ? { ...layout, panel: false } : showPanel(layout))
export const minimizePanel = (layout: Layout): Layout => ({ ...layout, panel: true, panelMin: !layout.panelMin })

export function pickView(layout: Layout, view: View): Layout {
  return layout.side && layout.view === view ? { ...layout, side: false } : { ...layout, side: true, view }
}

export function pickSide(layout: Layout, view: View, narrow: boolean, overlay: boolean): { layout: Layout; overlay: boolean } {
  if (!narrow) return { layout: pickView(layout, view), overlay }
  if (overlay && layout.view === view) return { layout, overlay: false }
  return { layout: layout.view === view ? layout : { ...layout, view }, overlay: true }
}

export const showSideView = (layout: Layout, view: View): Layout => (layout.side && layout.view === view ? layout : { ...layout, side: true, view })

export function tabOpened(seen: { paths: ReadonlySet<string>; active: string | null }, paths: string[], active: string | null): boolean {
  if (paths.some((p) => !seen.paths.has(p))) return true
  return !!active && !!seen.active && active !== seen.active && paths.includes(seen.active)
}

function normalizeEditor(raw: unknown): StoredEditor | null {
  const groups = restore(raw, () => true)
  return groups.groups.length ? serialize(groups) : null
}

export function fromStored(raw: Partial<Layout>): Layout {
  const merged = { ...DEFAULT_LAYOUT, ...raw }
  return {
    ...merged,
    view: VIEW_IDS.includes(merged.view) ? merged.view : DEFAULT_LAYOUT.view,
    sideWidth: clamp(merged.sideWidth, SIDE_MIN, SIDE_MAX),
    editorShare: clampShare(merged.editorShare),
    panelMin: merged.panelMin === true,
    chat: pane(merged.chat),
    editorPane: pane(merged.editorPane),
    editor: normalizeEditor(merged.editor),
  }
}

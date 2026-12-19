import { describe, expect, it } from 'vitest'
import { CHAT_MIN, DEFAULT_LAYOUT, EDITOR_MIN, STRIP, clampShare, closePane, effectiveLayout, pickSide, showSideView, tabOpened, fromStored, minimizePane, minimizePanel, pickView, showPanel, revealPane, togglePane, togglePanel } from './layout'

describe('pickView', () => {
  it('opens the sidebar on another view', () => {
    const got = pickView({ ...DEFAULT_LAYOUT, side: false, view: 'chats' }, 'git')
    expect(got.side).toBe(true)
    expect(got.view).toBe('git')
  })
  it('closes the sidebar when the open view is picked again', () => {
    expect(pickView({ ...DEFAULT_LAYOUT, side: true, view: 'chats' }, 'chats').side).toBe(false)
  })
})

describe('effectiveLayout', () => {
  const size = (s: string) => {
    const [width, height] = s.split('x').map(Number)
    return { width, height }
  }
  const at = (s: string, focus: 'editor' | 'chat' = 'chat', layout = DEFAULT_LAYOUT) => effectiveLayout(layout, size(s), focus)

  it.each([
    ['720x480', 'overlay', 264, 'strip', 28, 'docked', 624],
    ['800x600', 'overlay', 264, 'strip', 28, 'docked', 704],
    ['1024x640', 'overlay', 264, 'docked', 529, 'docked', 427],
    ['1366x768', 'docked', 264, 'docked', 569, 'docked', 459],
    ['1920x1080', 'docked', 264, 'docked', 873, 'docked', 709],
    ['2560x1440', 'docked', 264, 'docked', 1225, 'docked', 997],
    ['900x1400', 'overlay', 264, 'docked', 412, 'docked', 420],
  ])('%s with a file open and the chat focused', (s, side, sideWidth, editor, editorWidth, chat, chatWidth) => {
    const got = at(s)
    expect(got.side).toMatchObject({ mode: side, width: sideWidth })
    expect(got.editor).toEqual({ mode: editor, width: editorWidth })
    expect(got.chat).toEqual({ mode: chat, width: chatWidth })
    expect(got.panel.mode).toBe('hidden')
  })

  it('keeps the last focused region open when both do not fit', () => {
    expect(at('800x600', 'editor')).toMatchObject({ editor: { mode: 'docked', width: 704 }, chat: { mode: 'strip', width: STRIP } })
    expect(at('720x480', 'editor')).toMatchObject({ editor: { mode: 'docked', width: 624 }, chat: { mode: 'strip' } })
  })

  it('never goes below the chat and editor minimums when both are docked', () => {
    for (const editorShare of [0.25, 0.75]) {
      for (const s of ['1024x640', '1366x768', '900x1400']) {
        const got = at(s, 'chat', { ...DEFAULT_LAYOUT, editorShare })
        expect(got.editor.width).toBeGreaterThanOrEqual(EDITOR_MIN)
        expect(got.chat.width).toBeGreaterThanOrEqual(CHAT_MIN)
      }
    }
  })

  it('gives the whole row to one region when the other is closed or minimized', () => {
    expect(at('800x600', 'editor', { ...DEFAULT_LAYOUT, chat: 'closed' })).toMatchObject({ editor: { mode: 'docked', width: 738 }, chat: { mode: 'hidden', width: 0 } })
    expect(at('1024x640', 'chat', { ...DEFAULT_LAYOUT, editorPane: 'min' })).toMatchObject({ editor: { mode: 'strip' }, chat: { mode: 'docked', width: 928 } })
  })

  it('docks the sidebar from 1100 px and caps it at 40% of the window', () => {
    expect(at('1099x700').side.mode).toBe('overlay')
    expect(at('1100x700', 'chat', { ...DEFAULT_LAYOUT, chat: 'closed' }).side.mode).toBe('docked')
    expect(at('1100x700', 'chat', { ...DEFAULT_LAYOUT, side: false, chat: 'closed' }).side.mode).toBe('hidden')
    expect(at('720x480', 'chat', { ...DEFAULT_LAYOUT, sideWidth: 480 }).side).toEqual({ mode: 'overlay', width: 288, max: 288 })
    expect(at('1920x1080', 'chat', { ...DEFAULT_LAYOUT, sideWidth: 480 }).side.width).toBe(480)
  })

  it.each([
    ['1100x700', 'overlay', 'docked', 'docked'],
    ['1150x700', 'docked', 'docked', 'docked'],
    ['1186x700', 'docked', 'docked', 'docked'],
    ['1200x700', 'docked', 'docked', 'docked'],
  ])('%s with editor and chat open docks the sidebar only when both still fit', (s, side, editor, chat) => {
    const got = at(s)
    expect(got.side.mode).toBe(side)
    expect(got.editor.mode).toBe(editor)
    expect(got.chat.mode).toBe(chat)
    expect(got.editor.width).toBeGreaterThanOrEqual(EDITOR_MIN)
    expect(got.chat.width).toBeGreaterThanOrEqual(CHAT_MIN)
  })

  it('docks the sidebar at 1100 when only one region is open', () => {
    expect(at('1100x700', 'chat', { ...DEFAULT_LAYOUT, editorPane: 'closed' }).side.mode).toBe('docked')
    expect(at('1100x700', 'chat', { ...DEFAULT_LAYOUT, editorPane: 'min' }).side.mode).toBe('docked')
  })

  it('counts a wider saved sidebar when deciding to dock', () => {
    expect(at('1200x700', 'chat', { ...DEFAULT_LAYOUT, sideWidth: 400 }).side.mode).toBe('overlay')
  })

  it('stops the docked sidebar at the widest size that keeps it docked at 1280 with a file open', () => {
    const got = at('1280x800')
    expect(got.side).toEqual({ mode: 'docked', width: 264, max: 426 })
    const dragged = at('1280x800', 'chat', { ...DEFAULT_LAYOUT, sideWidth: got.side.max })
    expect(dragged.side.mode).toBe('docked')
    expect(dragged.editor.mode).toBe('docked')
    expect(dragged.chat.mode).toBe('docked')
    expect(at('1280x800', 'chat', { ...DEFAULT_LAYOUT, sideWidth: got.side.max + 1 }).side.mode).toBe('overlay')
    expect(at('1280x800', 'chat', { ...DEFAULT_LAYOUT, editorPane: 'closed' }).side.max).toBe(480)
  })

  it('keeps the panel between 120 px and the useful height minus 240', () => {
    const panel = { ...DEFAULT_LAYOUT, panel: true, panelHeight: 400 }
    expect(at('720x480', 'chat', panel).panel).toEqual({ mode: 'docked', height: 188, max: 188 })
    expect(at('1366x768', 'chat', panel).panel).toMatchObject({ mode: 'docked', height: 400 })
    expect(at('1366x768', 'chat', { ...panel, panelHeight: 10 }).panel.height).toBe(120)
    expect(at('1366x768', 'chat', { ...panel, panelMin: true }).panel).toMatchObject({ mode: 'strip', height: STRIP })
  })

  it('shows the panel minimized when the window is too low for both', () => {
    expect(at('1024x400', 'chat', { ...DEFAULT_LAYOUT, panel: true }).panel).toMatchObject({ mode: 'strip', height: STRIP })
  })

  it('never changes the saved layout', () => {
    const saved = Object.freeze({ ...DEFAULT_LAYOUT, panel: true })
    const copy = { ...saved }
    effectiveLayout(saved, size('720x480'), 'chat')
    expect(saved).toEqual(copy)
    expect(at('2560x1440', 'chat', saved).editor.mode).toBe('docked')
  })
})

describe('fromStored', () => {
  it('fills missing fields with defaults', () => {
    expect(fromStored({ panel: true })).toEqual({ ...DEFAULT_LAYOUT, panel: true })
  })
  it('drops an unknown view and clamps the sidebar width', () => {
    const got = fromStored({ view: 'nope' as never, sideWidth: 9000 })
    expect(got.view).toBe('chats')
    expect(got.sideWidth).toBe(480)
  })
  it('clamps the editor share', () => {
    expect(fromStored({ editorShare: 0.05 }).editorShare).toBe(0.25)
    expect(fromStored({ editorShare: 3 }).editorShare).toBe(0.75)
    expect(fromStored({ editorShare: Number.NaN }).editorShare).toBe(0.55)
  })
  it('keeps a valid editor layout and drops a broken one', () => {
    const editor = { groups: [{ tabs: ['a', 'b'], active: 'b' }, { tabs: ['c'], active: 'c' }], activeGroup: 1, widths: [0.6, 0.4] }
    expect(fromStored({ editor }).editor).toEqual(editor)
    expect(fromStored({ editor: { groups: 'x' } as never }).editor).toBeNull()
    expect(fromStored({ editor: null }).editor).toBeNull()
  })
})

describe('panes', () => {
  it('defaults every region to open', () => {
    expect(fromStored({})).toMatchObject({ chat: 'open', editorPane: 'open', panelMin: false })
  })
  it('keeps valid pane values and resets invalid ones', () => {
    expect(fromStored({ chat: 'min', editorPane: 'closed', panelMin: true })).toMatchObject({ chat: 'min', editorPane: 'closed', panelMin: true })
    expect(fromStored({ chat: 'gone' as never, editorPane: 4 as never, panelMin: 'yes' as never })).toMatchObject({ chat: 'open', editorPane: 'open', panelMin: false })
  })
  it('toggle flips open and closed, and a minimized pane opens', () => {
    expect(togglePane(DEFAULT_LAYOUT, 'chat').chat).toBe('closed')
    expect(togglePane({ ...DEFAULT_LAYOUT, chat: 'closed' }, 'chat').chat).toBe('open')
    expect(togglePane({ ...DEFAULT_LAYOUT, chat: 'min' }, 'chat').chat).toBe('open')
  })
  it('minimize flips open and min, and a closed pane minimizes', () => {
    expect(minimizePane(DEFAULT_LAYOUT, 'editorPane').editorPane).toBe('min')
    expect(minimizePane({ ...DEFAULT_LAYOUT, editorPane: 'min' }, 'editorPane').editorPane).toBe('open')
    expect(minimizePane({ ...DEFAULT_LAYOUT, editorPane: 'closed' }, 'editorPane').editorPane).toBe('min')
  })
  it('close and reveal', () => {
    expect(closePane(DEFAULT_LAYOUT, 'chat').chat).toBe('closed')
    expect(revealPane({ ...DEFAULT_LAYOUT, chat: 'closed' }, 'chat').chat).toBe('open')
    expect(revealPane(DEFAULT_LAYOUT, 'chat')).toBe(DEFAULT_LAYOUT)
  })
  it('panel toggle restores a minimized panel before closing it', () => {
    expect(togglePanel({ ...DEFAULT_LAYOUT, panel: true, panelMin: true })).toMatchObject({ panel: true, panelMin: false })
    expect(togglePanel({ ...DEFAULT_LAYOUT, panel: true })).toMatchObject({ panel: false })
    expect(togglePanel(DEFAULT_LAYOUT)).toMatchObject({ panel: true, panelMin: false })
  })
  it('showPanel opens the panel and clears the minimized flag', () => {
    expect(showPanel({ ...DEFAULT_LAYOUT, panel: true, panelMin: true })).toMatchObject({ panel: true, panelMin: false })
    expect(showPanel(DEFAULT_LAYOUT)).toMatchObject({ panel: true, panelMin: false })
  })
  it('minimizing the panel shows it as a bar and a second call restores it', () => {
    const bar = minimizePanel(DEFAULT_LAYOUT)
    expect(bar).toMatchObject({ panel: true, panelMin: true })
    expect(minimizePanel(bar).panelMin).toBe(false)
  })
})

describe('pickSide', () => {
  it('toggles the docked sidebar like pickView when the window is wide', () => {
    expect(pickSide({ ...DEFAULT_LAYOUT, view: 'chats' }, 'chats', false, false)).toEqual({ layout: { ...DEFAULT_LAYOUT, side: false }, overlay: false })
  })
  it('opens the overlay without touching the saved sidebar when narrow', () => {
    const got = pickSide({ ...DEFAULT_LAYOUT, side: false }, 'git', true, false)
    expect(got.overlay).toBe(true)
    expect(got.layout).toMatchObject({ side: false, view: 'git' })
  })
  it('closes the overlay when its own view is picked again and switches views otherwise', () => {
    expect(pickSide(DEFAULT_LAYOUT, 'chats', true, true)).toEqual({ layout: DEFAULT_LAYOUT, overlay: false })
    expect(pickSide(DEFAULT_LAYOUT, 'files', true, true)).toMatchObject({ layout: { view: 'files' }, overlay: true })
    expect(pickSide(DEFAULT_LAYOUT, 'chats', true, false)).toEqual({ layout: DEFAULT_LAYOUT, overlay: true })
  })
})

describe('showSideView', () => {
  it('shows the view and keeps the same layout when it is already shown', () => {
    expect(showSideView({ ...DEFAULT_LAYOUT, side: false }, 'work')).toMatchObject({ side: true, view: 'work' })
    const shown = { ...DEFAULT_LAYOUT, view: 'work' as const }
    expect(showSideView(shown, 'work')).toBe(shown)
  })
})

describe('tabOpened', () => {
  const seen = { paths: new Set(['a', 'b']), active: 'a' }
  it('counts a new tab or a switch to another open tab', () => {
    expect(tabOpened(seen, ['a', 'b', 'c'], 'c')).toBe(true)
    expect(tabOpened(seen, ['a', 'b'], 'b')).toBe(true)
  })
  it('ignores closing tabs', () => {
    expect(tabOpened(seen, ['b'], 'b')).toBe(false)
    expect(tabOpened(seen, [], null)).toBe(false)
    expect(tabOpened(seen, ['a'], 'a')).toBe(false)
  })
})

describe('clampShare', () => {
  it('keeps a dragged share inside the stored range', () => {
    expect(clampShare(0.9)).toBe(0.75)
    expect(clampShare(0.1)).toBe(0.25)
    expect(clampShare(0.5)).toBe(0.5)
  })
})

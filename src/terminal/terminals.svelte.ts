export type TermTab = { id: string; name: string; ptyId: string; exited: boolean; startup?: string; started?: boolean; onEnd?: () => void }

export type PinnedId = 'yeet' | 'output'

export const PINNED_NAMES: Record<PinnedId, string> = { yeet: 'Yeet', output: 'Studio Output' }

export const terms = $state<{ tabs: TermTab[]; pinned: PinnedId[]; active: string | null }>({ tabs: [], pinned: [], active: null })

const order = (): string[] => [...terms.pinned, ...terms.tabs.map((t) => t.id)]

export const panelEmpty = (): boolean => terms.tabs.length === 0 && terms.pinned.length === 0

function pickNeighbour(id: string) {
  if (terms.active !== id) return
  const ids = order()
  const at = ids.indexOf(id)
  terms.active = ids[at + 1] ?? ids[at - 1] ?? null
}

export function openPinned(id: PinnedId) {
  if (!terms.pinned.includes(id)) terms.pinned.push(id)
  terms.active = id
}

export function closePinned(id: PinnedId) {
  const at = terms.pinned.indexOf(id)
  if (at < 0) return
  pickNeighbour(id)
  terms.pinned.splice(at, 1)
}

let serial = 0

export function nextName(tabs: TermTab[]): string {
  const used = new Set(tabs.map((t) => /^Terminal (\d+)$/.exec(t.name)?.[1]).filter(Boolean).map(Number))
  let n = 1
  while (used.has(n)) n++
  return `Terminal ${n}`
}

export function addTerminal(): TermTab {
  serial++
  const tab: TermTab = { id: `t${serial}`, name: nextName(terms.tabs), ptyId: `t${serial}_0`, exited: false }
  terms.tabs.push(tab)
  terms.active = tab.id
  return tab
}

export function openTask(name: string, line: string, onEnd?: () => void): TermTab {
  const tab = addTerminal()
  tab.name = name
  tab.startup = line
  if (onEnd) {
    let done = false
    tab.onEnd = () => {
      if (done) return
      done = true
      onEnd()
    }
  }
  return terms.tabs.find((t) => t.id === tab.id)!
}

export function soloTab(name: string, line: string): TermTab {
  serial++
  const tab = $state<TermTab>({ id: `s${serial}`, name, ptyId: `s${serial}_0`, exited: false, startup: line })
  return tab
}

export function closeTerminal(id: string) {
  const at = terms.tabs.findIndex((t) => t.id === id)
  if (at < 0) return
  pickNeighbour(id)
  const [tab] = terms.tabs.splice(at, 1)
  tab.onEnd?.()
}

export function renameTerminal(id: string, name: string) {
  const tab = terms.tabs.find((t) => t.id === id)
  const clean = name.trim()
  if (tab && clean) tab.name = clean
}

export function restartTerminal(id: string) {
  const tab = terms.tabs.find((t) => t.id === id)
  if (!tab) return
  serial++
  tab.ptyId = `${tab.id}_${serial}`
  tab.exited = false
}

export function resetTerminals() {
  terms.tabs = []
  terms.pinned = []
  terms.active = null
  serial = 0
}

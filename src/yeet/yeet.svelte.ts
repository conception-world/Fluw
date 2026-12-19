import { register } from '../lib/commands.svelte'
import { projectOpen } from '../lib/ipc'
import type { MenuItem } from '../lib/menu'
import { fail } from '../git/fail'
import { frame, setLayout } from '../frame/layout.svelte'
import { showPanel } from '../lib/layout'
import { openPinned } from '../terminal/terminals.svelte'
import type { StudioState } from '../studio/ipc'
import { confirm } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import * as ipc from './ipc'
import type { CreateOutcome, YeetPhase, YeetStatus } from './ipc'

export type ChipTone = 'good' | 'busy' | 'away' | 'bad'

export const LOG_LIMIT = 500

export const yeet = $state<{ status: YeetStatus; log: string[]; ui: 'create' | 'guide' | null; busy: boolean; syncing: boolean }>({
  status: { phase: { kind: 'stopped' }, connected: false, remember: false, daemonFound: true },
  log: [],
  ui: null,
  busy: false,
  syncing: false,
})

export const NO_PLUGIN = 'Studio isn\'t connected to Yeet. Open Set up Yeet from the Studio button at the top left'
export const REVIEW_IN_STUDIO = 'Review the sync in Studio'
export const NOT_TAKEN = 'No other editor is running Yeet'

const OWNERS = new Map([
  ['vscode', 'VS Code'],
  ['fluw', 'Another Fluw window'],
])

const NAMED = /^[a-z][a-z0-9._-]{0,23}$/i

const owner = (editor?: string) => OWNERS.get(editor ?? '') ?? (editor && NAMED.test(editor) ? editor[0].toUpperCase() + editor.slice(1) : 'Another editor')

const files = (n: number) => `${n.toLocaleString('en-US')} ${n === 1 ? 'file' : 'files'}`

export const ownedElsewhere = (phase: YeetPhase) => phase.kind === 'taken' || phase.kind === 'locked'

export function phaseLine(phase: YeetPhase, connected = true): string {
  switch (phase.kind) {
    case 'stopped':
      return 'Yeet stopped'
    case 'starting':
      return phase.scanned === undefined ? 'Yeet starting' : `Yeet scanning project… (${files(phase.scanned)})`
    case 'running':
      return connected ? `Yeet running on port ${phase.port}` : `Yeet connecting on port ${phase.port}…`
    case 'taken':
      return `${owner(phase.editor)} is running Yeet`
    case 'locked':
      return `Another Yeet is already running for this project${phase.pid === undefined ? '' : ` (pid ${phase.pid})`}`
    case 'crashed':
      return `Yeet crashed: ${phase.message}`
  }
}

export function chipView(studio: StudioState, phase: YeetPhase, connected = true, syncing = false, inUse = true): { label: string; tone: ChipTone; tip: string } {
  const label = !studio.open ? 'Studio closed' : studio.place === null ? 'No place' : `place ${studio.place}`
  if (!inUse) {
    const tone: ChipTone = !studio.open ? 'bad' : studio.place === null ? 'busy' : 'good'
    const tip = !studio.open ? 'Open Roblox Studio' : studio.place === null ? 'Link a place to use the Output and tests' : 'Linked through the Studio MCP'
    return { label, tone, tip }
  }
  const up = phase.kind === 'running' && connected
  const tone: ChipTone = !studio.open
    ? 'bad'
    : ownedElsewhere(phase)
      ? 'away'
      : phase.kind === 'starting' || (phase.kind === 'running' && (!connected || syncing))
        ? 'busy'
        : up
          ? 'good'
          : 'bad'
  return { label, tone, tip: syncing && up ? 'Yeet syncing…' : phaseLine(phase, connected) }
}

export type MenuActions = {
  guide: () => void
  toggle: () => void
  takeOver: () => void
  syncStudio: () => void
  syncIde: () => void
  pair: () => void
  create: () => void
  showLog: () => void
}

export function yeetMenu(status: YeetStatus, a: MenuActions): MenuItem[] {
  const { kind } = status.phase
  const on = kind === 'running' || kind === 'starting'
  const elsewhere = ownedElsewhere(status.phase)
  const items: MenuItem[] = [{ label: 'Set up Yeet…', run: a.guide }, { label: on ? 'Stop Yeet' : 'Start Yeet', run: a.toggle, disabled: elsewhere }]
  if (elsewhere) items.push({ label: 'Take over Yeet', run: a.takeOver })
  items.push(
    { separator: true },
    { label: 'Sync from Studio', run: a.syncStudio, disabled: !status.connected },
    { label: 'Sync from IDE', run: a.syncIde, disabled: !status.connected },
    { label: 'Pair Studio', run: a.pair, disabled: !status.connected },
    { separator: true },
    { label: 'Create project…', run: a.create, disabled: on || elsewhere },
    { label: 'Show log', keys: 'Mod+Shift+Y', run: a.showLog },
  )
  return items
}

export function createdText(outcome: CreateOutcome): string {
  const n = outcome.created.length
  return n === 0 ? 'Project already set up' : `Created ${n} ${n === 1 ? 'file' : 'files'}`
}

export function pushLog(lines: string[], line: string): string[] {
  const next = [...lines, line]
  return next.length > LOG_LIMIT ? next.slice(next.length - LOG_LIMIT) : next
}

const apply = (status: YeetStatus) => void (yeet.status = status)

async function act<T>(task: () => Promise<T>): Promise<T | null> {
  try {
    return await task()
  } catch (e) {
    fail(e)
    return null
  }
}

export async function startYeet(ask = true): Promise<void> {
  if (ask && (await act(ipc.yeetHasProject)) === false) return openGuide()
  const s = await act(ipc.yeetStart)
  if (s) apply(s)
}
export const stopYeet = () => act(ipc.yeetStop).then((s) => s && apply(s))
export const takeOver = async () => {
  if (!ownedElsewhere(yeet.status.phase)) return toast(NOT_TAKEN)
  const s = await act(ipc.yeetTakeOver)
  if (s) apply(s)
}
export const toggleYeet = () => (['running', 'starting'].includes(yeet.status.phase.kind) ? stopYeet() : startYeet())
export async function syncFrom(from: 'studio' | 'ide') {
  if (yeet.syncing) return
  yeet.syncing = true
  try {
    if (yeet.status.phase.kind === 'running') {
      const plugin = await act(ipc.yeetPlugin)
      if (plugin === false) toast(NO_PLUGIN)
      if (plugin !== true) return
    }
    if ((await act(() => ipc.yeetSync(from))) !== null) toast(REVIEW_IN_STUDIO)
  } finally {
    yeet.syncing = false
  }
}
export const pairStudio = () => act(ipc.yeetPair)

export async function createProject(name: string, overwrite: boolean): Promise<CreateOutcome | null> {
  if (yeet.busy) return null
  yeet.busy = true
  try {
    return await act(() => ipc.yeetCreate(name, overwrite))
  } finally {
    yeet.busy = false
  }
}

export function showLog() {
  if (!frame.layout.panel || frame.layout.panelMin) setLayout(showPanel(frame.layout), { now: true })
  openPinned('yeet')
}

export const openCreate = () => void (yeet.ui = 'create')
export const openGuide = () => void (yeet.ui = 'guide')

export const menuActions: MenuActions = {
  guide: openGuide,
  toggle: () => void toggleYeet(),
  takeOver: () => void takeOver(),
  syncStudio: () => void syncFrom('studio'),
  syncIde: () => void syncFrom('ide'),
  pair: () => void pairStudio(),
  create: openCreate,
  showLog,
}

async function askOpen(path: string) {
  const name = path.split(/[\\/]/).filter(Boolean).at(-1) ?? path
  if (await confirm({ title: 'Open project', text: `Open ${name} in a new window?\n${path}`, ok: 'Open' })) {
    await projectOpen(path).catch((e) => toast(String(e)))
  }
}

export function watchYeet(): () => void {
  let live = true
  const subs = [
    ipc.onYeetChanged(apply),
    ipc.onYeetLog((line) => void (yeet.log = pushLog(yeet.log, line))),
    ipc.onYeetOpen((path) => void askOpen(path)),
  ]
  void Promise.all([ipc.yeetStatus(), ipc.yeetLog()])
    .then(([status, log]) => {
      if (!live) return
      apply(status)
      yeet.log = log.slice(-LOG_LIMIT)
      if (status.remember && status.phase.kind === 'stopped') void startYeet(false)
    })
    .catch(fail)
  const disposers = [
    register({ id: 'yeet.guide', label: 'Yeet: Set up', run: openGuide }),
    register({ id: 'yeet.start', label: 'Yeet: Start', run: () => void startYeet() }),
    register({ id: 'yeet.stop', label: 'Yeet: Stop', run: () => void stopYeet() }),
    register({ id: 'yeet.takeOver', label: 'Yeet: Take over', run: () => void takeOver() }),
    register({ id: 'yeet.syncStudio', label: 'Yeet: Sync from Studio', run: () => void syncFrom('studio') }),
    register({ id: 'yeet.syncIde', label: 'Yeet: Sync from IDE', run: () => void syncFrom('ide') }),
    register({ id: 'yeet.pair', label: 'Yeet: Pair Studio', run: () => void pairStudio() }),
    register({ id: 'yeet.create', label: 'Yeet: Create project', run: openCreate }),
    register({ id: 'yeet.log', label: 'View: Yeet log', keys: 'Mod+Shift+Y', run: showLog }),
  ]
  return () => {
    live = false
    disposers.forEach((d) => d())
    subs.forEach((s) => void s.then((unlisten) => unlisten()))
  }
}

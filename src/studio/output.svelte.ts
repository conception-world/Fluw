import { register } from '../lib/commands.svelte'
import { onFsChanged, fsReadText } from '../files/fs'
import { frame, setLayout } from '../frame/layout.svelte'
import { showPanel } from '../lib/layout'
import { openPinned } from '../terminal/terminals.svelte'
import { studioOutput, type Console } from './ipc'
import { fixText, mainSpot, parseOutput, scriptIndex, type ErrorEntry, type Index, type OutputRow, type SourceNode } from './output'
import { ask } from '../chat/state.svelte'
import { fail } from '../git/fail'

export const POLL_MS = 2000
export const RETRY_MS = 10_000
export const SOURCEMAP = 'sourcemap.json'

export async function loadIndex(): Promise<Index | null> {
  try {
    return scriptIndex(JSON.parse(await fsReadText(SOURCEMAP)) as SourceNode)
  } catch {
    return null
  }
}

export class StudioOut {
  state = $state.raw<Console | null>(null)
  rows = $state.raw<OutputRow[]>([])
  index = $state.raw<Index | null>(null)
  private text = ''
  private on = false
  private reading = false
  private timer: ReturnType<typeof setTimeout> | undefined

  get place(): number {
    return this.state && 'place' in this.state ? this.state.place : 0
  }

  async refresh() {
    const next = await studioOutput().catch((e): Console => ({ kind: 'failed', message: String(e) }))
    this.state = next
    if (next.kind !== 'ready') return
    if (next.text === this.text && this.rows.length) return
    this.text = next.text
    this.index = await loadIndex()
    this.rows = parseOutput(next.text, this.index)
  }

  async reloadIndex() {
    this.index = await loadIndex()
    this.rows = parseOutput(this.text, this.index)
  }

  watch(on: boolean) {
    if (on === this.on) return
    this.on = on
    clearTimeout(this.timer)
    if (!on) return
    if (!this.reading) void this.loop()
  }

  private async loop() {
    this.reading = true
    try {
      await this.refresh()
    } finally {
      this.reading = false
      if (this.on) this.timer = setTimeout(() => void this.loop(), this.state?.kind === 'failed' ? RETRY_MS : POLL_MS)
    }
  }
}

export const studioOut = new StudioOut()

export function showOutput() {
  if (!frame.layout.panel || frame.layout.panelMin) setLayout(showPanel(frame.layout), { now: true })
  openPinned('output')
}

export function askFix(entry: ErrorEntry) {
  const spot = mainSpot(entry)
  void ask({ text: fixText(entry), file: spot?.file ?? undefined }).catch(fail)
}

const focusedError = (): ErrorEntry | null => {
  const at = document.activeElement?.closest<HTMLElement>('[data-error]')?.dataset.error
  const row = at === undefined ? undefined : studioOut.rows[Number(at)]
  return row?.kind === 'error' ? row : null
}

export function watchOutput(): () => void {
  const disposers = [
    register({ id: 'studio.output', label: 'View: Studio Output', keys: 'Mod+Shift+U', run: showOutput }),
    register({ id: 'studio.askFix', label: 'Studio Output: Ask for a fix', keys: 'Mod+L', when: () => !!focusedError(), run: () => {
      const entry = focusedError()
      if (entry) askFix(entry)
    } }),
  ]
  const fs = onFsChanged((paths) => {
    if (paths.includes(SOURCEMAP)) void studioOut.reloadIndex()
  })
  return () => {
    disposers.forEach((d) => d())
    void fs.then((unlisten) => unlisten())
  }
}

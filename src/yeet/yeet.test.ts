import { describe, expect, it } from 'vitest'
import { chipView, createdText, phaseLine, pushLog, yeetMenu, LOG_LIMIT, type MenuActions } from './yeet.svelte'
import type { YeetPhase, YeetStatus } from './ipc'
import type { StudioState } from '../studio/ipc'

const phases: YeetPhase[] = [
  { kind: 'stopped' },
  { kind: 'starting' },
  { kind: 'running', port: 34872 },
  { kind: 'crashed', message: 'port busy' },
  { kind: 'taken', pid: 9, port: 34872 },
]
const states: StudioState[] = [
  { open: true, place: 4242 },
  { open: true, place: null },
  { open: false, place: null },
  { open: false, place: 4242 },
]

describe('chip', () => {
  it('labels every Studio state', () => {
    expect(states.map((s) => chipView(s, phases[0]).label)).toEqual(['place 4242', 'No place', 'Studio closed', 'Studio closed'])
  })

  it('is green when connected, yellow while connecting, blue when another editor has Yeet, red otherwise', () => {
    for (const phase of phases)
      for (const s of states) {
        const want = !s.open ? 'bad' : phase.kind === 'running' ? 'good' : phase.kind === 'starting' ? 'busy' : phase.kind === 'taken' ? 'away' : 'bad'
        expect(chipView(s, phase).tone).toBe(want)
      }
  })

  it('without Yeet is green with a linked place, yellow without one and red with Studio closed', () => {
    expect(states.map((s) => chipView(s, { kind: 'stopped' }, false, false, false).tone)).toEqual(['good', 'busy', 'bad', 'bad'])
    expect(chipView(states[1], { kind: 'stopped' }, false, false, false).tip).toBe('Link a place to use the Output and tests')
  })

  it('turns yellow while a sync runs', () => {
    const view = chipView(states[0], phases[2], true, true)
    expect(view.tone).toBe('busy')
    expect(view.tip).toBe('Yeet syncing…')
  })

  it('describes the Yeet phase in one line', () => {
    expect(phases.map((p) => phaseLine(p))).toEqual([
      'Yeet stopped',
      'Yeet starting',
      'Yeet running on port 34872',
      'Yeet crashed: port busy',
      'Another editor is running Yeet',
    ])
    expect(chipView(states[0], phases[2]).tip).toBe('Yeet running on port 34872')
  })
})

const actions = Object.fromEntries(['guide', 'toggle', 'takeOver', 'syncStudio', 'syncIde', 'pair', 'create', 'showLog'].map((k) => [k, () => {}])) as MenuActions
const entry = (phase: YeetPhase, connected = false): Record<string, boolean | undefined> => {
  const status: YeetStatus = { phase, connected, remember: false, daemonFound: true }
  return Object.fromEntries(yeetMenu(status, actions).flatMap((i) => ('separator' in i ? [] : [[i.label, i.disabled ?? false]])))
}

describe('menu', () => {
  it('offers Start while stopped or crashed, Stop while starting or running', () => {
    expect(entry(phases[0])['Start Yeet']).toBe(false)
    expect(entry(phases[3])['Start Yeet']).toBe(false)
    expect(entry(phases[1])).toHaveProperty('Stop Yeet', false)
    expect(entry(phases[2], true)).toHaveProperty('Stop Yeet', false)
  })

  it('shows Take over only when another editor owns the daemon, and blocks Start then', () => {
    expect(entry(phases[4])).toMatchObject({ 'Take over Yeet': false, 'Start Yeet': true })
    for (const p of phases.slice(0, 4)) expect(entry(p)).not.toHaveProperty('Take over Yeet')
  })

  it('enables the sync and pair items only when connected', () => {
    for (const label of ['Sync from Studio', 'Sync from IDE', 'Pair Studio']) {
      expect(entry(phases[2], false)[label]).toBe(true)
      expect(entry(phases[2], true)[label]).toBe(false)
    }
  })

  it('allows Create project only while no daemon runs for the project', () => {
    expect(phases.map((p) => entry(p)['Create project…'])).toEqual([false, true, true, false, true])
  })

  it('always shows the log and the setup guide', () => {
    for (const p of phases) expect(entry(p)).toMatchObject({ 'Show log': false, 'Set up Yeet…': false })
  })
})

describe('who runs Yeet', () => {
  it('names the editor that owns the daemon, and falls back to another editor', () => {
    const taken = (editor?: string): YeetPhase => ({ kind: 'taken', pid: 1, port: 34872, editor })
    expect(phaseLine(taken('vscode'))).toBe('VS Code is running Yeet')
    expect(phaseLine(taken('fluw'))).toBe('Another Fluw window is running Yeet')
    expect(phaseLine(taken())).toBe('Another editor is running Yeet')
    expect(phaseLine(taken('cursor'))).toBe('Cursor is running Yeet')
    expect(phaseLine(taken('constructor'))).toBe('Constructor is running Yeet')
    expect(phaseLine(taken('<b>x</b> y'))).toBe('Another editor is running Yeet')
  })

  it('says another Yeet holds the folder, with the pid when the daemon knows it', () => {
    expect(phaseLine({ kind: 'locked', pid: 4321 })).toBe('Another Yeet is already running for this project (pid 4321)')
    expect(phaseLine({ kind: 'locked' })).toBe('Another Yeet is already running for this project')
  })

  it('counts files in the chip while the daemon scans', () => {
    expect(chipView(states[0], { kind: 'starting', scanned: 1234 }).tip).toBe('Yeet scanning project… (1,234 files)')
    expect(phaseLine({ kind: 'starting', scanned: 1 })).toBe('Yeet scanning project… (1 file)')
    expect(phaseLine({ kind: 'starting', scanned: 0 })).toBe('Yeet scanning project… (0 files)')
  })

  it('offers Take over and blocks Start and Create while another Yeet holds the folder', () => {
    expect(entry({ kind: 'locked', pid: 4321 })).toMatchObject({ 'Take over Yeet': false, 'Start Yeet': true, 'Create project…': true })
    expect(entry({ kind: 'locked' })).toMatchObject({ 'Take over Yeet': false })
  })
})

describe('log and results', () => {
  it('keeps only the last lines', () => {
    let lines: string[] = []
    for (let i = 0; i < LOG_LIMIT + 5; i++) lines = pushLog(lines, `l${i}`)
    expect(lines).toHaveLength(LOG_LIMIT)
    expect(lines[0]).toBe('l5')
  })

  it('words the create result', () => {
    const base = { skipped: [], conflicts: [] }
    expect(createdText({ ...base, created: Array(9).fill('a') })).toBe('Created 9 files')
    expect(createdText({ ...base, created: ['a'] })).toBe('Created 1 file')
    expect(createdText({ ...base, created: [] })).toBe('Project already set up')
  })
})

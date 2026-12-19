import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { inTauri, project, sample } from '../lib/ipc'

export type YeetPhase =
  | { kind: 'stopped' }
  | { kind: 'starting'; scanned?: number }
  | { kind: 'running'; port: number }
  | { kind: 'crashed'; message: string }
  | { kind: 'taken'; pid: number; port: number; editor?: string }
  | { kind: 'locked'; pid?: number }
export type YeetStatus = { phase: YeetPhase; connected: boolean; remember: boolean; daemonFound: boolean }

export const usesYeet = (status: YeetStatus): boolean => status.remember || status.phase.kind !== 'stopped'
export type CreateOutcome = { created: string[]; skipped: string[]; conflicts: string[] }

const proj = project ?? ''

const SAMPLE_LOG = [
  'Yeet 1.4.2 listening on 34872',
  'Studio plugin connected (place 4242)',
  'Synced 42 files from IDE',
  'Updated src/server/Pets.server.luau',
  'Updated src/shared/Config.luau',
  'Studio changed ReplicatedStorage/Shared/Remotes',
]

const sampled = (): YeetStatus => {
  const kind = sample('yeet') ?? 'stopped'
  const phase: YeetPhase =
    kind === 'running'
      ? { kind: 'running', port: 34872 }
      : kind === 'taken'
        ? { kind: 'taken', pid: 5120, port: 34872 }
        : kind === 'crashed'
          ? { kind: 'crashed', message: 'Port 34872 is already in use' }
          : { kind: 'stopped' }
  return { phase, connected: kind === 'running', remember: false, daemonFound: true }
}

let fake: YeetStatus | null = null
const current = (): YeetStatus => (fake ??= sampled())
const set = (phase: YeetPhase, connected: boolean): YeetStatus => (fake = { ...current(), phase, connected })

export const yeetStatus = (): Promise<YeetStatus> =>
  inTauri ? invoke('yeet_status', { project: proj }) : Promise.resolve(current())

export const yeetStart = (): Promise<YeetStatus> =>
  inTauri ? invoke('yeet_start', { project: proj }) : Promise.resolve(set({ kind: 'running', port: 34872 }, true))

export const yeetStop = (): Promise<YeetStatus> =>
  inTauri ? invoke('yeet_stop', { project: proj }) : Promise.resolve(set({ kind: 'stopped' }, false))

export const yeetTakeOver = (): Promise<YeetStatus> =>
  inTauri ? invoke('yeet_take_over', { project: proj }) : Promise.resolve(set({ kind: 'running', port: 34872 }, true))

export const yeetCreate = (name: string, overwrite: boolean): Promise<CreateOutcome> =>
  inTauri
    ? invoke('yeet_create', { project: proj, name, overwrite })
    : Promise.resolve(
        sample('conflicts') && !overwrite
          ? { created: [], skipped: [], conflicts: ['default.project.json', 'src/server/Main.server.luau', 'src/client/Main.client.luau'] }
          : { created: Array.from({ length: 9 }, (_, i) => `file${i}`), skipped: [], conflicts: [] },
      )

export const yeetPlugin = (): Promise<boolean> => (inTauri ? invoke('yeet_plugin') : Promise.resolve(true))

export const yeetPluginInstalled = (): Promise<boolean> => (inTauri ? invoke('yeet_plugin_installed') : Promise.resolve(sample('plugin') !== '0'))

export const yeetPluginInstall = (): Promise<void> => (inTauri ? invoke('yeet_plugin_install') : Promise.resolve())

export const yeetHasProject = (): Promise<boolean> => (inTauri ? invoke('yeet_has_project', { project: proj }) : Promise.resolve(sample('yeetProject') !== '0'))

export const yeetSync =(from: 'studio' | 'ide'): Promise<void> => (inTauri ? invoke('yeet_sync', { from }) : Promise.resolve())

export const yeetPair = (): Promise<void> => (inTauri ? invoke('yeet_pair', { project: proj }) : Promise.resolve())

export const yeetLog = (): Promise<string[]> => (inTauri ? invoke('yeet_log') : Promise.resolve(sample('log') === '0' ? [] : SAMPLE_LOG))

export const onYeetChanged = (handler: (status: YeetStatus) => void): Promise<() => void> =>
  inTauri ? listen<YeetStatus>('yeet:changed', (e) => handler(e.payload)) : Promise.resolve(() => {})

export const onYeetLog = (handler: (line: string) => void): Promise<() => void> =>
  inTauri ? listen<string>('yeet:log', (e) => handler(e.payload)) : Promise.resolve(() => {})

export const onYeetOpen = (handler: (path: string) => void): Promise<() => void> =>
  inTauri ? listen<string>('yeet:open', (e) => handler(e.payload)) : Promise.resolve(() => {})

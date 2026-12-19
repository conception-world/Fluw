import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'
import type { Changes, CheckResult, FileDiff, Restored } from '../chat/types'
import type { Touched } from './review'

const proj = project ?? ''

const SAMPLE_BASE = 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678'

const SAMPLE_CHANGES: Changes = {
  base: SAMPLE_BASE,
  files: [
    { path: 'src/server/PetService.luau', status: 'modified', added: 5, removed: 2, binary: false },
    { path: 'src/shared/Dash.luau', status: 'added', added: 4, removed: 0, binary: false },
    { path: 'src/client/OldDash.luau', status: 'deleted', added: 0, removed: 3, binary: false },
  ],
}

const SAMPLE_DIFFS: Record<string, FileDiff> = {
  'src/server/PetService.luau': {
    path: 'src/server/PetService.luau',
    binary: false,
    stamp: 'c0ffee01',
    hunks: [
      {
        oldStart: 12,
        oldLines: 5,
        newStart: 12,
        newLines: 6,
        lines: [
          { sign: ' ', text: 'function PetService.equip(player: Player, petId: string)' },
          { sign: '-', text: '\tlocal pet = Pets[petId]' },
          { sign: '+', text: '\tlocal pet = Pets[petId]' },
          { sign: '+', text: '\tif not pet then' },
          { sign: '+', text: '\t\treturn false' },
          { sign: ' ', text: '\tend' },
          { sign: ' ', text: '\tEquipped[player] = pet' },
        ],
      },
      {
        oldStart: 40,
        oldLines: 4,
        newStart: 41,
        newLines: 5,
        lines: [
          { sign: ' ', text: 'function PetService.unequip(player: Player)' },
          { sign: '-', text: '\tEquipped[player] = nil' },
          { sign: '+', text: '\tEquipped[player] = nil' },
          { sign: '+', text: '\tPetChanged:FireClient(player, nil)' },
          { sign: ' ', text: 'end' },
        ],
      },
    ],
  },
  'src/shared/Dash.luau': {
    path: 'src/shared/Dash.luau',
    binary: false,
    stamp: 'c0ffee02',
    hunks: [
      {
        oldStart: 0,
        oldLines: 0,
        newStart: 1,
        newLines: 4,
        lines: [
          { sign: '+', text: 'local Dash = {}' },
          { sign: '+', text: 'Dash.SPEED = 80' },
          { sign: '+', text: 'Dash.COOLDOWN = 0.4' },
          { sign: '+', text: 'return Dash' },
        ],
      },
    ],
  },
  'src/client/OldDash.luau': {
    path: 'src/client/OldDash.luau',
    binary: false,
    stamp: '',
    hunks: [
      {
        oldStart: 1,
        oldLines: 3,
        newStart: 0,
        newLines: 0,
        lines: [
          { sign: '-', text: 'local OldDash = {}' },
          { sign: '-', text: 'OldDash.SPEED = 60' },
          { sign: '-', text: 'return OldDash' },
        ],
      },
    ],
  },
}

const SAMPLE_CHECKS: CheckResult[] = [
  { name: 'Selene', ok: true, output: '' },
  {
    name: 'StyLua',
    ok: false,
    output: 'Diff in src/server/PetService.luau at line 14:\n-\tif not pet then return false end\n+\tif not pet then\n+\t\treturn false\n+\tend',
  },
]

export const gitReady = (): Promise<boolean> => (inTauri ? invoke('git_ready', { project: proj }) : Promise.resolve(!location.search.includes('nogit=1')))

export const gitInit = (): Promise<void> => (inTauri ? invoke('git_init', { project: proj }) : Promise.resolve())

export const reviewChanges = (base: string): Promise<Changes> =>
  inTauri ? invoke('review_changes', { project: proj, base }) : Promise.resolve({ ...SAMPLE_CHANGES, base })

export const reviewFile = (base: string, path: string): Promise<FileDiff> =>
  inTauri
    ? invoke('review_file', { project: proj, base, path })
    : Promise.resolve(SAMPLE_DIFFS[path] ?? { path, binary: false, stamp: '', hunks: [] })

export const reviewDiscard = (base: string, path: string, hunk: number | null, stamp: string): Promise<void> =>
  inTauri ? invoke('review_discard', { project: proj, base, path, hunk, stamp }) : Promise.resolve()

export const reviewChecks = (): Promise<CheckResult[]> =>
  inTauri ? invoke('review_checks', { project: proj }) : new Promise((r) => setTimeout(() => r(SAMPLE_CHECKS), 2500))

export const reviewCommit = (id: string, base: string, message: string): Promise<string> =>
  inTauri ? invoke('review_commit', { project: proj, id, base, message }) : Promise.resolve(SAMPLE_BASE)

export const chatRestore = (id: string, to: string, label: string): Promise<Restored> =>
  inTauri ? invoke('chat_restore', { project: proj, id, to, label }) : Promise.resolve({ files: 3, undo: SAMPLE_BASE })

export const chatTouchedByOthers = (id: string, paths: string[], since: number): Promise<Touched[]> =>
  inTauri
    ? invoke('chat_touched_by_others', { project: proj, id, paths, since })
    : Promise.resolve(location.search.includes('others=1') ? [{ chat: 'c-2', title: 'Fix pet dash', paths: paths.slice(0, 2) }] : [])

export const reviewPointTime = (rev: string): Promise<number> => (inTauri ? invoke('review_point_time', { project: proj, rev }) : Promise.resolve(0))

import { invoke } from '@tauri-apps/api/core'
import { inTauri, project, sample } from '../lib/ipc'

export type StudioState = { open: boolean; place: number | null }

export const studioRunning = (): Promise<boolean> =>
  inTauri ? invoke('studio_running') : Promise.resolve(sample('studio') !== 'closed')

export const studioPlace = (): Promise<number | null> =>
  inTauri ? invoke('studio_place', { project: project ?? '' }) : Promise.resolve(sample('studio') === 'noplace' ? null : 4242)

export type OpenPlace = { place: number; name: string }

export const studioPlaces = (): Promise<OpenPlace[]> =>
  inTauri ? invoke('studio_places', { project: project ?? '' }) : Promise.resolve([{ place: 4242, name: 'Obby Run' }, { place: 111, name: 'Test place' }])

export const studioLink = (place: number | null): Promise<number | null> =>
  inTauri ? invoke('studio_link', { project: project ?? '', place }) : Promise.resolve(place)

export type Console =
  | { kind: 'ready'; place: number; text: string }
  | { kind: 'noPlace' }
  | { kind: 'noMcp'; path: string }
  | { kind: 'closed'; place: number; others: number[] }
  | { kind: 'failed'; message: string }

const SAMPLE_OUTPUT = [
  'Yeet plugin loaded v0.7.0',
  'Pets loaded: 12',
  "ServerScriptService.Pets:11: attempt to index nil with 'Name'",
  'Stack Begin',
  "Script 'ServerScriptService.Pets', Line 11",
  "Script 'ServerScriptService.Packages.Promise', Line 80",
  'Stack End',
  'Player1 joined',
  "Players.Player1.PlayerScripts.Dash:4: attempt to perform arithmetic on nil",
  'Stack Begin',
  "Script 'Players.Player1.PlayerScripts.Dash', Line 4",
  'Stack End',
  "Players.Player1.PlayerScripts.Dash:4: attempt to perform arithmetic on nil",
  'Stack Begin',
  "Script 'Players.Player1.PlayerScripts.Dash', Line 4",
  'Stack End',
  "Players.Player1.PlayerScripts.Dash:4: attempt to perform arithmetic on nil",
  'Stack Begin',
  "Script 'Players.Player1.PlayerScripts.Dash', Line 4",
  'Stack End',
  `Infinite yield possible on 'ReplicatedStorage:WaitForChild("Remotes")'`,
  'Stack Begin',
  "Script 'ServerScriptService.Pets', Line 2",
  'Stack End',
  "Workspace.Lobby.Sign:1: Expected identifier when parsing expression, got ')'",
].join('\n')

const sampledConsole = (): Console => {
  switch (sample('output')) {
    case 'noplace':
      return { kind: 'noPlace' }
    case 'nomcp':
      return { kind: 'noMcp', path: 'C:\\Users\\you\\AppData\\Local\\Roblox\\mcp.bat' }
    case 'closed':
      return { kind: 'closed', place: 4242, others: [111] }
    case 'failed':
      return { kind: 'failed', message: "The Studio MCP didn't respond in 10 s." }
    case 'empty':
      return { kind: 'ready', place: 4242, text: '' }
    default:
      return { kind: 'ready', place: 4242, text: SAMPLE_OUTPUT + (fakeMark ? `\n${sampleTestText()}` : '') }
  }
}

export const studioOutput = (): Promise<Console> =>
  inTauri ? invoke('studio_output', { project: project ?? '' }) : Promise.resolve(sampledConsole())

export type StudioMode = 'edit' | 'play'

let fakeMode: StudioMode = 'edit'
let fakeMark = ''

const SAMPLE_TEST_ERRORS = [
  "ServerScriptService.Pets:11: attempt to index nil with 'Name'",
  'Stack Begin',
  "Script 'ServerScriptService.Pets', Line 11",
  'Stack End',
  "Players.Player1.PlayerScripts.Dash:4: attempt to perform arithmetic on nil",
  'Stack Begin',
  "Script 'Players.Player1.PlayerScripts.Dash', Line 4",
  'Stack End',
].join('\n')

export const studioMode = (): Promise<StudioMode> =>
  inTauri ? invoke('studio_mode', { project: project ?? '' }) : Promise.resolve(fakeMode)

export const studioPlay = (start: boolean): Promise<void> => {
  if (inTauri) return invoke('studio_play', { project: project ?? '', start })
  fakeMode = start ? 'play' : 'edit'
  if (start && sample('play') !== 'hold') setTimeout(() => (fakeMode = 'edit'), 2500)
  return Promise.resolve()
}

export const studioSources = (paths: string[][]): Promise<(string | null)[]> =>
  inTauri ? invoke('studio_sources', { project: project ?? '', paths }) : Promise.resolve(paths.map(() => null))

export const studioMark = (nonce: string): Promise<void> => {
  if (inTauri) return invoke('studio_mark', { project: project ?? '', nonce })
  fakeMark = nonce
  return Promise.resolve()
}

export const studioOthers = (): Promise<number> =>
  inTauri ? invoke('studio_others', { project: project ?? '' }) : Promise.resolve(0)

const sampleTestText = (): string => (fakeMark ? `${fakeMark}\n${sample('play') === 'errors' ? SAMPLE_TEST_ERRORS : 'Player1 joined'}` : '')

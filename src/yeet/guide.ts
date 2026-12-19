import type { YeetPhase } from './ipc'

export type GuideState = { plugin: boolean; project: boolean; phase: YeetPhase; connected: boolean; studio: boolean }

export type GuideAction = 'plugin' | 'create' | 'start' | 'takeOver'

export type GuideStep = { id: 'plugin' | 'project' | 'start' | 'connect'; title: string; text: string; done: boolean; action?: GuideAction; blocked?: boolean }

export function guideSteps(s: GuideState): GuideStep[] {
  const kind = s.phase.kind
  const on = kind === 'running' || kind === 'starting'
  const up = kind === 'running' && s.connected
  const elsewhere = kind === 'taken' || kind === 'locked'
  return [
    {
      id: 'plugin',
      title: 'Install the Yeet plugin in Studio',
      text: s.plugin ? 'Installed' : 'Fluw puts it in your Studio plugins folder. Restart Studio afterwards',
      done: s.plugin,
      action: s.plugin ? undefined : 'plugin',
    },
    {
      id: 'project',
      title: 'Give this folder a Yeet project',
      text: s.project ? 'default.project.json is here' : 'Yeet needs default.project.json to know where each script goes. Create one here',
      done: s.project,
      action: s.project ? undefined : 'create',
    },
    {
      id: 'start',
      title: 'Turn on Yeet in Fluw',
      text: up && kind === 'running' ? `Running on port ${s.phase.port}` : on ? 'Starting…' : elsewhere ? 'Another window or editor is running Yeet for this folder' : kind === 'crashed' ? `It stopped: ${s.phase.message}` : 'Fluw starts Yeet for this folder',
      done: up,
      action: on ? undefined : elsewhere ? 'takeOver' : 'start',
      blocked: !on && !elsewhere && !s.project,
    },
    {
      id: 'connect',
      title: 'Connect from Studio',
      text: up && s.studio ? 'Connected. Scripts now sync both ways' : 'In Studio, open the Plugins tab and click Yeet. Under Project, pick this folder (press Refresh if it isn\'t listed), then press Connect',
      done: up && s.studio,
    },
  ]
}

export const GUIDE_LABELS: Record<GuideAction, string> = { plugin: 'Install plugin', create: 'Create project…', start: 'Start Yeet', takeOver: 'Take over' }

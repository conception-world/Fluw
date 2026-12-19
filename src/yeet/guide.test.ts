import { describe, expect, it } from 'vitest'
import { guideSteps, type GuideState } from './guide'

const fresh: GuideState = { plugin: false, project: false, phase: { kind: 'stopped' }, connected: false, studio: false }
const step = (s: GuideState, id: string) => guideSteps(s).find((x) => x.id === id)!

describe('Yeet guide', () => {
  it('starts with the plugin and the project file, and waits on them to start', () => {
    expect(guideSteps(fresh).map((x) => [x.id, x.done, x.action ?? null])).toEqual([
      ['plugin', false, 'plugin'],
      ['project', false, 'create'],
      ['start', false, 'start'],
      ['connect', false, null],
    ])
    expect(step(fresh, 'start').blocked).toBe(true)
    expect(step({ ...fresh, project: true }, 'start').blocked).toBe(false)
  })

  it('follows Yeet as it runs and Studio connects', () => {
    const running: GuideState = { plugin: true, project: true, phase: { kind: 'running', port: 34872 }, connected: false, studio: false }
    expect(step(running, 'start')).toMatchObject({ done: false, text: 'Starting…', action: undefined })
    const up = { ...running, connected: true }
    expect(step(up, 'start')).toMatchObject({ done: true, text: 'Running on port 34872' })
    expect(step(up, 'connect').done).toBe(false)
    expect(guideSteps({ ...up, studio: true }).every((x) => x.done)).toBe(true)
  })

  it('waits for the Studio plugin itself, not just the channel to Yeet', () => {
    const up: GuideState = { plugin: true, project: true, phase: { kind: 'running', port: 34872 }, connected: true, studio: false }
    expect(step(up, 'connect')).toMatchObject({ done: false })
    expect(step({ ...up, connected: false, studio: true }, 'connect').done).toBe(false)
  })

  it('offers to take over when another editor runs Yeet', () => {
    expect(step({ ...fresh, project: true, phase: { kind: 'taken', pid: 1, port: 34872 } }, 'start')).toMatchObject({ action: 'takeOver', blocked: false })
  })
})

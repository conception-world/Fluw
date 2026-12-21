import { invoke } from '@tauri-apps/api/core'
import { listen, type EventCallback, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { open } from '@tauri-apps/plugin-dialog'
import type { Layout } from './layout'
import { many, stress } from './stress'

export type Recent = { path: string; name: string; opened: number }

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const listenHere = <T>(event: string, handler: EventCallback<T>): Promise<UnlistenFn> =>
  listen<T>(event, handler, { target: getCurrentWebviewWindow().label })

export const project: string | null =
  typeof window === 'undefined'
    ? null
    : (window.__FLUW_PROJECT__ ?? (inTauri ? null : new URLSearchParams(location.search).get('project')))

export const sample = (key: string): string | null =>
  inTauri || typeof location === 'undefined' ? null : new URLSearchParams(location.search).get(key)

const preview = {
  recent: [
    { path: 'D:/Games/ObbyRun', name: 'ObbyRun', opened: 0 },
    { path: 'D:/Games/TycoonKit', name: 'TycoonKit', opened: 0 },
    { path: 'D:/Games/PetQuest', name: 'PetQuest', opened: 0 },
  ] as Recent[],
  layouts: new Map<string, Layout>(),
}

export const windowFocus = (focused: boolean): Promise<void> =>
  inTauri ? invoke('window_focus', { focused }) : Promise.resolve()

export const recentList = (): Promise<Recent[]> =>
  inTauri ? invoke('recent_list') : Promise.resolve(preview.recent)

export const projectOpen = (path: string): Promise<void> =>
  inTauri ? invoke('project_open', { path }) : Promise.resolve()

export const layoutGet = (path: string): Promise<Partial<Layout>> =>
  inTauri ? invoke('layout_get', { path }) : Promise.resolve(preview.layouts.get(path) ?? ({ ...(sample('view') ? { view: sample('view') as Layout['view'] } : {}), ...(stress ? { editor: { groups: [{ tabs: many(30, (i) => `src/stress-${i + 1}-a-long-tab-name.luau`), active: 'src/stress-1-a-long-tab-name.luau' }], activeGroup: 0, widths: [1] } } : {}), ...JSON.parse(sample('layout') ?? '{}') }))

export const layoutSet = (path: string, layout: Layout): Promise<void> =>
  inTauri ? invoke('layout_set', { path, layout }) : Promise.resolve(void preview.layouts.set(path, layout))

export async function pickFolder(): Promise<string | null> {
  if (!inTauri) return null
  const picked = await open({ directory: true })
  return typeof picked === 'string' ? picked : null
}

export async function openFolder(): Promise<boolean> {
  const path = await pickFolder()
  if (!path) return false
  await projectOpen(path)
  return true
}

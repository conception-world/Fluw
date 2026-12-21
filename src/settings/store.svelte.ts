import { getCurrentWebview } from '@tauri-apps/api/webview'
import { onMonaco } from '../editor/lazy'
import { setShortcuts } from '../lib/commands.svelte'
import { inTauri } from '../lib/ipc'
import { toast } from '../ui/toast.svelte'
import { DEFAULT_SETTINGS, onSettingsChanged, settingsGet, settingsSet, type Settings } from './ipc'

export { formatTokens, parseTokens } from './tokens'

export const settings = $state<{ value: Settings; open: boolean; loaded: boolean; section: string | null; query: string }>({ value: DEFAULT_SETTINGS, open: false, loaded: false, section: null, query: '' })

export const openSettings = (section: string | null = null) => {
  settings.section = section
  settings.open = true
}
export const closeSettings = () => (settings.open = false)
export const toggleSettings = () => (settings.open = !settings.open)

export async function saveSettings(change: (current: Settings) => Settings): Promise<void> {
  try {
    settings.value = await settingsSet(change($state.snapshot(settings.value)))
  } catch (e) {
    toast(String(e))
  }
}

export const applyZoom = (zoom: number): Promise<void> => (inTauri ? getCurrentWebview().setZoom(zoom / 100).catch(() => {}) : Promise.resolve())

export function watchSettings(): () => void {
  let stopped = false
  let unlisten: (() => void) | null = null
  void settingsGet()
    .then((value) => {
      if (stopped) return
      settings.value = value
      settings.loaded = true
    })
    .catch((e) => toast(String(e)))
  void onSettingsChanged((value) => (settings.value = value)).then((off) => (stopped ? off() : (unlisten = off)))
  const stopEffects = $effect.root(() => {
    const zoom = $derived(settings.loaded ? settings.value.appearance.zoom : null)
    const codeSize = $derived(settings.value.appearance.codeSize)
    const tabSize = $derived(settings.value.editor.tabSize)
    const wordWrap = $derived(settings.value.editor.wordWrap)
    $effect(() => setShortcuts(settings.value.shortcuts))
    $effect(() => {
      if (zoom !== null) void applyZoom(zoom)
    })
    $effect(() => {
      const prefs = { codeSize, tabSize, wordWrap }
      onMonaco((m) => m.applyCodePrefs(prefs))
    })
  })
  return () => {
    stopped = true
    unlisten?.()
    stopEffects()
  }
}

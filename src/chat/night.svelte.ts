import { toast } from '../ui/toast.svelte'
import { nightAdd, nightClear, nightList, nightRemove, nightReport, nightSendNow, onNightChanged } from '../settings/ipc'
import type { NightItem, NightReport } from './types'

export const night = $state<{ items: NightItem[]; report: NightReport | null }>({ items: [], report: null })

export async function refreshNight(): Promise<void> {
  const [items, report] = await Promise.all([nightList(), nightReport()])
  night.items = items
  night.report = report
}

export function watchNight(): () => void {
  let stopped = false
  let unlisten: (() => void) | null = null
  const reload = () => void refreshNight().catch((e) => toast(String(e)))
  reload()
  void onNightChanged(reload).then((off) => (stopped ? off() : (unlisten = off)))
  return () => {
    stopped = true
    unlisten?.()
  }
}

const after = (work: Promise<unknown>) => work.then(refreshNight)

export const queueTonight = (chat: string, text: string, attachments: string[]) => after(nightAdd(chat, text, attachments))
export const removeNight = (id: string) => after(nightRemove(id))
export const sendNightNow = (id: string) => after(nightSendNow(id))
export const clearNightReport = () => after(nightClear())

import { invoke } from '@tauri-apps/api/core'
import { inTauri, sample } from '../lib/ipc'
import { confirm } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'

export type UpdateCheck = { current: string; version: string | null; notes: string; local: boolean; announce: boolean }

export const RELEASES = 'https://github.com/conception-world/Fluw/releases'

const preview = (): UpdateCheck => {
  const mode = sample('update')
  const version = mode && mode !== 'local' ? mode : null
  return { current: '0.3.0', version, notes: version ? 'Faster project open and clearer Studio errors' : '', local: mode === 'local', announce: !!version }
}

export const updateCheck = (manual: boolean): Promise<UpdateCheck> =>
  inTauri ? invoke<UpdateCheck>('update_check', { manual }) : Promise.resolve(preview())

const updateInstall = (confirmed: boolean): Promise<number | null> =>
  inTauri ? invoke<number | null>('update_install', { confirmed }) : Promise.resolve(null)

export const busyText = (n: number) => `${n === 1 ? 'An agent is' : `${n} agents are`} still working. Updating now stops ${n === 1 ? 'it' : 'them'}`

export async function installUpdate() {
  try {
    const busy = await updateInstall(false)
    if (busy === null) return
    if (await confirm({ title: 'Update now?', text: busyText(busy), ok: 'Update now' })) await updateInstall(true)
  } catch (e) {
    toast(String(e))
  }
}

export async function announceUpdate() {
  const check = await updateCheck(false).catch(() => null)
  if (check?.announce && check.version && !check.local) {
    toast(`Fluw ${check.version} is available`, 20000, { label: 'Restart to update', run: () => void installUpdate() })
  }
}

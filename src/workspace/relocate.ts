import { renamePath } from '../editor/editors.svelte'
import { toast } from '../ui/toast.svelte'
import { loadSpace } from './space.svelte'
import type { Renamed, Tool } from './types'
import { flushUnder, linkToast } from './views'

export async function relocateItem(tool: Tool, path: string, change: () => Promise<Renamed>): Promise<Renamed | null> {
  try {
    await flushUnder(`Workspace/${tool === 'vault' ? 'Vault' : path}`)
    const moved = await change()
    renamePath(`Workspace/${path}`, `Workspace/${moved.path}`)
    await loadSpace([tool])
    linkToast(moved)
    return moved
  } catch (e) {
    toast(String(e))
    return null
  }
}

const parentOf = (path: string) => path.slice(0, path.lastIndexOf('/'))

export const moveTargets = (path: string, dirs: string[]) =>
  ['Vault', ...dirs].filter((d) => d !== parentOf(path) && d !== path && !d.startsWith(`${path}/`))

export const folderLabel = (dir: string) => (dir === 'Vault' ? 'Vault' : dir.slice(6).replaceAll('/', ' / '))

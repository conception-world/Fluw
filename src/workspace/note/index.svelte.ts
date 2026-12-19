import { toast } from '../../ui/toast.svelte'
import { onSpaceChanged, spaceIndex, spaceList } from '../ipc'
import type { IndexNote } from '../types'

export const vaultIndex = $state<{ notes: IndexNote[]; files: string[]; ready: boolean }>({ notes: [], files: [], ready: false })

export function serial(task: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null
  let again = false
  return () => {
    if (running) {
      again = true
      return running
    }
    running = (async () => {
      try {
        do {
          again = false
          await task()
        } while (again)
      } finally {
        running = null
      }
    })()
    return running
  }
}

async function load() {
  try {
    const [notes, items] = await Promise.all([spaceIndex('vault'), spaceList('vault')])
    vaultIndex.notes = notes
    vaultIndex.files = items.filter((i) => !i.dir).map((i) => i.path)
    vaultIndex.ready = true
  } catch (e) {
    toast(String(e))
  }
}

export const reloadVaultIndex = serial(load)

let started = false
let timer: ReturnType<typeof setTimeout> | undefined

export function watchVaultIndex() {
  if (started) return
  started = true
  void reloadVaultIndex()
  void onSpaceChanged((tool) => {
    if (tool !== 'vault') return
    clearTimeout(timer)
    timer = setTimeout(() => void reloadVaultIndex(), 300)
  })
}

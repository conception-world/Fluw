import { isReload, matches, type KeyEvent } from './keys'

export type Shortcut = { keys: string; run: () => void }

const reloadBlocked = new WeakSet<object>()

export function blockReload(e: KeyEvent & Pick<KeyboardEvent, 'preventDefault'>) {
  if (!isReload(e)) return
  e.preventDefault()
  reloadBlocked.add(e)
}

export const preventedElsewhere = (e: Pick<KeyboardEvent, 'defaultPrevented'>): boolean => e.defaultPrevented && !reloadBlocked.has(e)

export function listen(source: Shortcut[] | (() => Shortcut[])): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.repeat || preventedElsewhere(e) || document.querySelector('dialog[open]')) return
    const list = typeof source === 'function' ? source() : source
    const hit = list.find((s) => matches(e, s.keys))
    if (!hit) return
    e.preventDefault()
    hit.run()
  }
  addEventListener('keydown', onKey)
  return () => removeEventListener('keydown', onKey)
}

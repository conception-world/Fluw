import { hintKeys } from '../lib/commands.svelte'
import { keyLabel } from '../lib/keys'

export type TipValue = string | { text: string; keys?: string }

export function tip(node: HTMLElement, value: TipValue) {
  let current = value
  let timer = 0
  let el: HTMLDivElement | null = null

  const hide = () => {
    clearTimeout(timer)
    el?.remove()
    el = null
  }

  const show = () => {
    const { text, keys: given } = typeof current === 'string' ? { text: current, keys: undefined } : current
    const keys = hintKeys(given)
    if (!text) return
    el = document.createElement('div')
    el.className = 'tip'
    el.setAttribute('role', 'tooltip')
    el.textContent = text
    if (keys) {
      const kbd = document.createElement('kbd')
      kbd.textContent = keyLabel(keys)
      el.append(kbd)
    }
    document.body.append(el)
    const r = node.getBoundingClientRect()
    const t = el.getBoundingClientRect()
    const x = Math.max(8, Math.min(r.left + r.width / 2 - t.width / 2, innerWidth - t.width - 8))
    const below = r.bottom + 6 + t.height < innerHeight
    el.style.left = `${x}px`
    el.style.top = `${below ? r.bottom + 6 : r.top - t.height - 6}px`
  }

  const enter = () => {
    clearTimeout(timer)
    timer = window.setTimeout(show, 500)
  }

  const focusEnter = () => {
    if (node.matches(':focus-visible')) enter()
  }

  const events: [string, () => void][] = [
    ['pointerenter', enter],
    ['pointerleave', hide],
    ['pointerdown', hide],
    ['focus', focusEnter],
    ['blur', hide],
  ]
  for (const [name, fn] of events) node.addEventListener(name, fn)

  return {
    update(next: TipValue) {
      current = next
    },
    destroy() {
      hide()
      for (const [name, fn] of events) node.removeEventListener(name, fn)
    },
  }
}

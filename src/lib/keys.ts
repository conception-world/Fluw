export type KeyEvent = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>

export const isMac = typeof navigator !== 'undefined' && /Mac/.test(navigator.platform)

const MAC_SYMBOL: Record<string, string> = { Mod: '⌘', Alt: '⌥', Shift: '⇧' }

export const keyParts = (keys: string, mac = isMac): string[] => keys.split('+').map((k) => (mac ? (MAC_SYMBOL[k] ?? k) : k === 'Mod' ? 'Ctrl' : k))

export const keyLabel = (keys: string, mac = isMac): string => keyParts(keys, mac).join(mac ? '' : ' ')

export const isReload = (e: KeyEvent): boolean => e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')

const SHIFTED: Record<string, string> = { '`': '~' }

export function matches(e: KeyEvent, keys: string, mac = isMac): boolean {
  const parts = keys.split('+')
  const key = parts[parts.length - 1].toLowerCase()
  const pressed = e.key === ' ' ? 'space' : e.key.toLowerCase()
  const modDown = mac ? e.metaKey : e.ctrlKey
  const otherDown = mac ? e.ctrlKey : e.metaKey
  return (
    (pressed === key || (e.shiftKey && e.key === SHIFTED[key]) || (key === '`' && e.code === 'Backquote')) &&
    modDown === parts.includes('Mod') &&
    !otherDown &&
    e.altKey === parts.includes('Alt') &&
    e.shiftKey === parts.includes('Shift')
  )
}

export const RESERVED_KEYS = ['Mod+C', 'Mod+V', 'Mod+X', 'Mod+Z', 'Mod+A']

export const sameKeys = (a: string | null | undefined, b: string | null | undefined): boolean => !!a && !!b && a.toLowerCase() === b.toLowerCase()

export const isReserved = (keys: string): boolean => RESERVED_KEYS.some((r) => sameKeys(r, keys))

const MODIFIERS = ['Mod', 'Alt', 'Shift']
const FUNCTION_KEY = /^F([1-9]|1\d|2[0-4])$/

export function validKeys(keys: unknown): keys is string {
  if (typeof keys !== 'string') return false
  const parts = keys.split('+')
  const key = parts.pop()!
  const order = parts.map((p) => MODIFIERS.indexOf(p))
  return (
    key.length > 0 &&
    key.length <= 20 &&
    !/[\s\p{C}]/u.test(key) &&
    order.every((at, i) => at >= 0 && (i === 0 || at > order[i - 1])) &&
    (parts.includes('Mod') || parts.includes('Alt') || FUNCTION_KEY.test(key))
  )
}

export const allowedKeys = (keys: unknown): keys is string => validKeys(keys) && !isReserved(keys)

const NOT_A_KEY = ['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'CapsLock', 'Dead', 'Unidentified', 'Process', 'OS']

export function keysFrom(e: KeyEvent, mac = isMac): string | null {
  const key = e.code === 'Backquote' ? '`' : e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key
  if (NOT_A_KEY.includes(key)) return null
  const mods = [(mac ? e.metaKey : e.ctrlKey) && 'Mod', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter((m): m is string => !!m)
  const keys = [...mods, key].join('+')
  return validKeys(keys) ? keys : null
}

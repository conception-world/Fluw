import { allowedKeys, matches, sameKeys, type KeyEvent } from './keys'
import { listen, type Shortcut } from './shortcuts'

export type Command = { id: string; label: string; keys?: string; run: () => void; when?: () => boolean }
export type ShortcutMap = Record<string, string | null>
export type Bindable = Pick<Command, 'id' | 'label' | 'keys'>

const registry = $state<{ items: Command[]; known: Record<string, Bindable>; elsewhere: Record<string, Bindable>; map: ShortcutMap }>({ items: [], known: {}, elsewhere: {}, map: {} })

export function register(command: Command): () => void {
  registry.items.push(command)
  if (command.keys) registry.known[command.id] = { id: command.id, label: command.label, keys: command.keys }
  return () => {
    const at = registry.items.findIndex((c) => c.id === command.id && c.run === command.run)
    if (at >= 0) registry.items.splice(at, 1)
  }
}

export const list = (): Command[] => registry.items.filter((c) => c.when?.() ?? true)

export const run = (id: string) => list().find((c) => c.id === id)?.run()

export function effectiveKeys(command: Pick<Command, 'id' | 'keys'>, map: ShortcutMap): string | null {
  if (!command.keys) return null
  if (!Object.hasOwn(map, command.id)) return command.keys
  const keys = map[command.id]
  return keys === null ? null : allowedKeys(keys) ? keys : command.keys
}

export function conflictWith(id: string, keys: string, commands: Bindable[], map: ShortcutMap): Bindable | null {
  const shared = (c: Bindable) => sameKeys(c.keys, keys) && sameKeys(commands.find((o) => o.id === id)?.keys, keys)
  return commands.find((c) => c.id !== id && sameKeys(effectiveKeys(c, map), keys) && !shared(c)) ?? null
}

export function bindShortcut(map: ShortcutMap, command: Bindable, keys: string | null): ShortcutMap {
  const rest = { ...map }
  delete rest[command.id]
  return sameKeys(keys, command.keys) ? rest : { ...rest, [command.id]: keys }
}

export function setShortcuts(map: ShortcutMap) {
  registry.map = map
}

export const shortcutMap = (): ShortcutMap => registry.map

export function declareElsewhere(commands: Bindable[]) {
  for (const c of commands) registry.elsewhere[c.id] = c
}

export const bindable = (): Bindable[] => [...Object.values(registry.known), ...Object.values(registry.elsewhere).filter((c) => !registry.known[c.id])]

export const keysOf = (command: Pick<Command, 'id' | 'keys'>): string | null => effectiveKeys(command, registry.map)

export function hintKeys(keys: string | undefined): string | undefined {
  if (!keys) return undefined
  const command = bindable().find((c) => c.keys === keys)
  return command ? (keysOf(command) ?? undefined) : keys
}

export const bound = (): Shortcut[] =>
  list().flatMap((c) => {
    const keys = keysOf(c)
    return keys ? [{ keys, run: c.run }] : []
  })

export const listenCommands = () => listen(bound)

export const runKeys = (keys: string) => bound().find((s) => sameKeys(s.keys, keys))?.run()

export function pressed(e: KeyEvent, command: Bindable): boolean {
  const keys = keysOf(command)
  return !!keys && matches(e, keys)
}

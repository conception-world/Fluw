export type LuauState = 'off' | 'starting' | 'ready' | 'error'

export const luau = $state<{ state: LuauState; detail: string }>({ state: 'off', detail: '' })

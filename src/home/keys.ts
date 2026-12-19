export const RECENT_KEYS = Array.from({ length: 9 }, (_, i) => ({ id: `home.recent${i + 1}`, label: `Home: Open recent project ${i + 1}`, keys: `Mod+${i + 1}` }))

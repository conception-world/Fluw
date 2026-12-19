import type { RuleFile } from './ipc'

const READER_NAMES = { claude: 'Claude Code', codex: 'Codex', free: 'Free' } as const

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const kb = bytes / 1024
  return `${kb < 10 ? String(Number(kb.toFixed(1))) : Math.round(kb)} KB`
}

export function support(file: RuleFile): string {
  const names = file.readers.map((r) => READER_NAMES[r])
  const readers = names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]
  return `${file.scope} · read by ${readers}${file.mirror ? ' · copy of CLAUDE.md' : ''}`
}

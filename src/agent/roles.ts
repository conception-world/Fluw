import type { Agent } from './auto'

export type Role = { name: string; description: string; from: string; operator: string | null; model: string | null; body: string }

export function mentionedRole(text: string, names: string[]): string | null {
  for (const match of text.matchAll(/(^|[^\w@.])@([a-z0-9-]+)/gi)) {
    const name = match[2].toLowerCase()
    if (names.includes(name)) return name
  }
  return null
}

export function roleOperator(role: Role, current: string): Agent {
  if (role.operator === 'claude' || role.operator === 'codex' || role.operator === 'free') return role.operator
  return fromClaude(role) ? 'claude' : (current as Agent)
}

export const fromClaude = (role: Role) => role.from.startsWith('.claude/')

export function introduced(role: Role, earlier: string[]) {
  return earlier.some((t) => mentionedRole(t, [role.name]) === role.name)
}

export function withRole(role: Role, text: string, operator: string, first: boolean): string {
  if (operator === 'claude' && fromClaude(role)) {
    return text.replace(new RegExp(`(^|[^\\w@.])@${role.name}(?![\\w-])`, 'i'), `$1@agent-${role.name}`)
  }
  return first && role.body.trim() ? `${role.body.trim()}\n\n${text}` : text
}

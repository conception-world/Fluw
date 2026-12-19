import DEFAULT_RULES from './auto-default.md?raw'

export const AUTO_FILE = '.fluw/auto.md'
export { DEFAULT_RULES }

export type Agent = 'claude' | 'codex' | 'free'
export type AutoPick = { operator: Agent; model: string | null; effort: string | null; rule: string; reason: string }
export type Option = { agent: Agent; model: string; effort: string }
export type Rule = { name: string; words: string[]; options: Option[] }
export type Rules = { rules: Rule[]; fallback: Rule; problems: string[] }

export const AGENT_LABEL: Record<Agent, string> = { claude: 'Claude', codex: 'Codex', free: 'Free' }

const AGENTS: Agent[] = ['claude', 'codex', 'free']
const EFFORTS = new Set(['minimal', 'low', 'medium', 'high', 'xhigh', 'max'])
const ALNUM = /[\p{L}\p{N}]/u

export const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()

const listOf = (value: string) =>
  value
    .split(',')
    .map((v) => v.trim())
    .filter(Boolean)

export function optionOf(text: string): Option | null {
  const parts = text.trim().split(/\s+/)
  const agent = AGENTS.find((a) => a === parts[0]?.toLowerCase())
  if (!agent) return null
  parts.shift()
  const last = parts[parts.length - 1]?.toLowerCase()
  const effort = last && EFFORTS.has(last) ? last : ''
  if (effort) parts.pop()
  return parts.length > 1 ? null : { agent, model: parts[0] ?? '', effort }
}

export function parseRules(text: string): Rules {
  const problems: string[] = []
  const blocks: { name: string; lines: string[] }[] = []
  for (const raw of text.replace(/^﻿/, '').split(/\r?\n/)) {
    const line = raw.trim()
    const head = /^##\s+(.+)$/.exec(line)
    if (head) blocks.push({ name: head[1].trim(), lines: [] })
    else blocks[blocks.length - 1]?.lines.push(line)
  }
  const rules: Rule[] = []
  let fallback: Rule | undefined
  for (const { name, lines } of blocks) {
    const field = (...keys: string[]) => {
      const line = lines.find((l) => new RegExp(`^(?:${keys.join('|')})\\s*:`).test(fold(l)))
      return line === undefined ? '' : line.slice(line.indexOf(':') + 1)
    }
    const items = listOf(field('use', 'usar'))
    if (!items.length) {
      problems.push(`${AUTO_FILE}: rule ${name} has no Use line.`)
      continue
    }
    const options: Option[] = []
    for (const item of items) {
      const found = optionOf(item)
      if (found) options.push(found)
      else problems.push(`${AUTO_FILE}: in rule ${name}, couldn't understand "${item}". Write agent, model and effort, like claude opus high.`)
    }
    if (!options.length) continue
    if (['default', 'padrao'].includes(fold(name))) {
      fallback ??= { name, words: [], options }
      continue
    }
    const words = listOf(field('words', 'palavras'))
    if (words.length) rules.push({ name, words, options })
    else problems.push(`${AUTO_FILE}: rule ${name} has no Words line.`)
  }
  if (!fallback) problems.push(`${AUTO_FILE}: the Default rule is missing; Fluw uses its own.`)
  return { rules, fallback: fallback ?? parseRules(DEFAULT_RULES).fallback, problems }
}

export const BUILT_IN = parseRules(DEFAULT_RULES)

export const haystack = (text: string, names: string[] = [], image = false) => fold([text, ...names, image ? 'image' : ''].join('\n'))

function contains(hay: string, word: string) {
  const w = fold(word)
  for (let at = hay.indexOf(w); at >= 0; at = hay.indexOf(w, at + 1)) {
    if (at === 0 || !ALNUM.test(w[0]) || !ALNUM.test(hay[at - 1])) return true
  }
  return false
}

export function matchRule(rules: Rules, hay: string): { rule: Rule; word: string } | null {
  for (const rule of rules.rules) {
    const word = rule.words.find((w) => contains(hay, w))
    if (word) return { rule, word }
  }
  return null
}

const toPick = (o: Option, rule: string, reason: string): AutoPick => ({
  operator: o.agent,
  model: o.model || null,
  effort: o.effort || null,
  rule,
  reason,
})

export function picks(prompt: string, rules: Rules, installed: Agent[], image = false): AutoPick[] {
  const hit = matchRule(rules, haystack(prompt, [], image))
  const rule = hit?.rule ?? rules.fallback
  const why = hit ? `Rule ${rule.name} ("${hit.word}")` : `Rule ${rule.name}`
  const own = rule.options.filter((o) => installed.includes(o.agent))
  const options = own.length ? own : rules.fallback.options.filter((o) => installed.includes(o.agent))
  const unique = options.filter((o, i) => options.findIndex((p) => p.agent === o.agent && p.model === o.model && p.effort === o.effort) === i)
  const skipped = [...new Set(rule.options.filter((o) => !installed.includes(o.agent)).map((o) => AGENT_LABEL[o.agent]))]
  const reason = skipped.length ? `${why}; ${skipped.join(', ')} not installed` : why
  const list = unique.map((o) => toPick(o, rule.name, reason))
  return list.length ? list : [{ operator: 'claude', model: null, effort: null, rule: rule.name, reason: `${why}; no option installed` }]
}

export const pick = (prompt: string, rules: Rules, installed: Agent[], image = false): AutoPick => picks(prompt, rules, installed, image)[0]

export function pickLabel(p: Pick<AutoPick, 'operator' | 'model' | 'effort'>) {
  return [AGENT_LABEL[p.operator], p.model, p.effort].filter(Boolean).join(' · ')
}

export const chipText = (p: Pick<AutoPick, 'operator' | 'model' | 'effort'>) => `Auto: ${pickLabel(p)}`

export const touchesAuto = (paths: string[]) => paths.some((p) => /^\.fluw(\/auto\.md)?$/i.test(p))

export function ruleLines(rules: Rules): { words: string; to: string }[] {
  const to = (r: Rule) => r.options.map((o) => [o.agent, o.model, o.effort].filter(Boolean).join(' · ')).join('  /  ')
  return [...rules.rules.map((r) => ({ words: r.words.join(', '), to: to(r) })), { words: '*', to: to(rules.fallback) }]
}

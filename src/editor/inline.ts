export type Block = { at: number; del: number; add: string[] }

export const CONTEXT = 30
export const MAX_LINES = 500

export function inlineId(serial: number, now = Date.now()) {
  return `i${serial}_${now.toString(36)}`
}

export function hunks(a: string[], b: string[]): Block[] {
  const n = a.length
  const m = b.length
  const lcs = Array.from({ length: n + 1 }, () => new Int32Array(m + 1))
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) lcs[i][j] = a[i] === b[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1])
  }
  const out: Block[] = []
  let open: Block | null = null
  let i = 0
  let j = 0
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) {
      if (open) out.push(open)
      open = null
      i++
      j++
    } else if (j < m && (i === n || lcs[i][j + 1] >= lcs[i + 1][j])) {
      open ??= { at: i, del: 0, add: [] }
      open.add.push(b[j++])
    } else {
      open ??= { at: i, del: 0, add: [] }
      open.del++
      i++
    }
  }
  if (open) out.push(open)
  return out
}

export function fence(text: string, lang = '') {
  const longest = Math.max(2, ...[...text.matchAll(/`+/g)].map((m) => m[0].length))
  const bar = '`'.repeat(longest + 1)
  return `${bar}${lang}\n${text}\n${bar}`
}

export type PromptParts = { path: string; from: number; lang: string; before: string[]; lines: string[]; after: string[]; ask: string }

export function inlinePrompt(p: PromptParts) {
  const to = p.from + p.lines.length - 1
  const where = p.from === to ? `line ${p.from}` : `lines ${p.from} to ${to}`
  const parts = [
    `Inline edit in Fluw: rewrite only the current excerpt of \`${p.path}\` (${where}, ${p.lang || 'plain text'}) following the prompt. Do not use tools and do not change files. Reply only with the whole new excerpt, in a single code block, without explanation and keeping the indentation.`,
    `Prompt: ${p.ask.trim()}`,
  ]
  if (p.before.length) parts.push(`Before the excerpt (do not return it):\n${fence(p.before.join('\n'), p.lang)}`)
  parts.push(`Current excerpt:\n${fence(p.lines.join('\n'), p.lang)}`)
  if (p.after.length) parts.push(`After the excerpt (do not return it):\n${fence(p.after.join('\n'), p.lang)}`)
  return parts.join('\n\n')
}

export function replyCode(reply: string): string[] | null {
  const text = reply.replace(/\r\n?/g, '\n')
  const found = [...text.matchAll(/^(`{3,})[^\n`]*\n([\s\S]*?)^\1[ \t]*$/gm)].at(-1)
  if (found) return found[2] ? found[2].replace(/\n$/, '').split('\n') : []
  if (/^`{3,}/m.test(text) || !text.trim()) return null
  return text.replace(/\n+$/, '').split('\n')
}

export const rangeChanged = (sent: string, now: string) => sent.replace(/\r\n?/g, '\n') !== now.replace(/\r\n?/g, '\n')

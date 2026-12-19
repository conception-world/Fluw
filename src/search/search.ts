import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'
import { fsListFiles, fsReadText } from '../files/fs'

export type SearchQuery = { text: string; regex: boolean; caseSensitive: boolean; include: string }
export type Match = { line: number; col: number; len: number; shift: number; text: string }
export type FileMatches = { path: string; matches: Match[] }
export type SearchResult = { files: FileMatches[]; truncated: boolean }

export const MAX_RESULTS = 2000

export function parts(m: Match) {
  const start = m.col - 1 - m.shift
  if (start < 0 || start >= m.text.length) return { before: m.text, match: '', after: '' }
  return { before: m.text.slice(0, start), match: m.text.slice(start, start + m.len), after: m.text.slice(start + m.len) }
}

export async function sampleSearch(query: SearchQuery, paths: string[], read: (path: string) => Promise<string>): Promise<SearchResult> {
  const source = query.regex ? query.text : query.text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const re = new RegExp(source, query.caseSensitive ? 'g' : 'gi')
  const files: FileMatches[] = []
  for (const path of paths) {
    const matches: Match[] = []
    ;(await read(path)).split('\n').forEach((line, i) => {
      for (const hit of line.matchAll(re)) {
        if (!hit[0]) continue
        const lead = line.length - line.trimStart().length
        const shift = Math.max(Math.min(lead, hit.index), hit.index - 10)
        matches.push({ line: i + 1, col: hit.index + 1, len: hit[0].length, shift, text: line.slice(shift, shift + 240) })
      }
    })
    if (matches.length) files.push({ path, matches })
  }
  return { files, truncated: false }
}

export const searchText = (query: SearchQuery): Promise<SearchResult> =>
  inTauri ? invoke('search_text', { project: project ?? '', query }) : fsListFiles().then((paths) => sampleSearch(query, paths.filter((p) => /\.(luau|md|json)$/.test(p)), fsReadText))

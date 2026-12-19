export type Findable = { label: string; keywords: string[] }

export const findWords = (query: string): string[] => query.toLowerCase().split(/\s+/).filter(Boolean)

export function findSections<T extends Findable>(sections: T[], query: string): T[] {
  const words = findWords(query)
  if (!words.length) return sections
  return sections.filter((s) => {
    const text = [s.label, ...s.keywords].join(' ').toLowerCase()
    return words.every((w) => text.includes(w))
  })
}

export function findRanges(text: string, words: string[]): [number, number][] {
  const lower = text.toLowerCase()
  const ranges: [number, number][] = []
  for (const w of words) for (let i = lower.indexOf(w); i >= 0; i = lower.indexOf(w, i + w.length)) ranges.push([i, i + w.length])
  return ranges
}

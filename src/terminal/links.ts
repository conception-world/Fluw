export type Cell = { x: number; y: number }
export type FoundLink = { url: string; start: Cell; end: Cell }

const URL_PATTERN = /https?:\/\/[^\s"'<>`]+/g

export function findLinks(rows: string[], cols: number, firstRow: number): FoundLink[] {
  const text = rows.map((row, i) => (i < rows.length - 1 ? row.padEnd(cols).slice(0, cols) : row)).join('')
  const cell = (index: number): Cell => ({ x: (index % cols) + 1, y: firstRow + Math.floor(index / cols) })
  return [...text.matchAll(URL_PATTERN)].map((match) => {
    const url = match[0].replace(/[.,;:!?)\]]+$/, '')
    return { url, start: cell(match.index), end: cell(match.index + url.length - 1) }
  })
}

const UNITS: Record<string, number> = { k: 1_000, m: 1_000_000 }

export function formatTokens(count: number): string {
  if (count >= 1_000_000 || Math.round(count / 100) / 10 >= 1000) return `${+(count / 1_000_000).toFixed(2)}M`
  if (count >= 1_000) return `${+(count / 1_000).toFixed(1)}K`
  return String(count)
}

export function parseTokens(text: string): number | null {
  const match = /^(\d+(?:\.\d+)?)\s*([km])?$/i.exec(text.trim().replace(/[,_\s](?=\d{3}\b)/g, ''))
  if (!match) return null
  const value = Number(match[1]) * (UNITS[match[2]?.toLowerCase()] ?? 1)
  return Number.isFinite(value) ? Math.round(value) : null
}

const SCHEME = /^[a-z][a-z0-9+.-]*:/i

export function resolveRelative(folder: string, href: string): string | null {
  let clean: string
  try {
    clean = decodeURI(href.split(/[?#]/)[0])
  } catch {
    return null
  }
  if (!clean || SCHEME.test(clean)) return null
  const parts = clean.startsWith('/') ? [] : folder.split('/').filter(Boolean)
  for (const segment of clean.split('/')) {
    if (!segment || segment === '.') continue
    if (segment !== '..') parts.push(segment)
    else if (parts.length) parts.pop()
    else return null
  }
  return parts.length ? parts.join('/') : null
}

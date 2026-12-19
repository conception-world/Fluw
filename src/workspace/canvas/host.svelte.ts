import { SvelteMap } from 'svelte/reactivity'
import type { RenderHost } from '../render/md'
import { listAttachedImages, listFiles, readImage } from './data'
import { IMAGE, fileName } from './model'

let paths = $state<string[]>([])
const images = new SvelteMap<string, string>()
const asking = new Set<string>()

const key = (target: string) => target.split('#')[0].trim().replace(/\.md$/i, '').toLowerCase()
const find = (target: string) => {
  const wanted = target.trim().toLowerCase()
  const bare = key(target)
  return paths.find((p) => p.toLowerCase() === wanted) ?? paths.find((p) => key(p) === bare || key(fileName(p)) === bare)
}

export const canvasHost: RenderHost = {
  exists: (target) => !!find(target),
  image(target) {
    const found = IMAGE.test(target) ? find(target) : undefined
    if (!found) return null
    const cached = images.get(found)
    if (cached) return cached
    if (!asking.has(found)) {
      asking.add(found)
      readImage(found).then((src) => images.set(found, src), () => {})
    }
    return null
  },
}

export const resolveTarget = (target: string) => find(target) ?? null

export async function loadTargets() {
  const [files, attached] = await Promise.all([listFiles().catch(() => []), listAttachedImages().catch(() => [])])
  paths = [...files.map((f) => f.path), ...attached]
}

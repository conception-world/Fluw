import { onFsChanged } from '../files/fs'
import type { MenuItem } from '../lib/menu'
import { toast } from '../ui/toast.svelte'
import { studioLink, studioPlace, studioPlaces, studioRunning, type StudioState } from './ipc'

export const studio = $state<StudioState>({ open: false, place: null })

export const PLACE_FILES = ['.yeet/active-place.json', '.fluw/place.json']

const POLL_MS = 30_000

export const refreshOpen = () => studioRunning().then((open) => void (studio.open = open), () => {})

export const refreshPlace = () => studioPlace().then((place) => void (studio.place = place), () => {})

export const linkPlace = (place: number | null) =>
  studioLink(place).then(
    (linked) => void (studio.place = linked),
    (e) => toast(String(e)),
  )

export async function placeItems(): Promise<MenuItem[]> {
  const open = await studioPlaces()
  const items: MenuItem[] = open.length
    ? open.map((p) => ({ label: `${p.name || 'Place'} · ${p.place}`, checked: studio.place === p.place, run: () => void linkPlace(p.place) }))
    : [{ label: 'No published place open in Studio', run: () => {}, disabled: true }]
  if (studio.place !== null) items.push({ separator: true }, { label: 'Unlink place', run: () => void linkPlace(null) })
  return items
}

export function watchStudio(): () => void {
  void refreshOpen()
  void refreshPlace()
  const timer = setInterval(() => void refreshOpen(), POLL_MS)
  const focus = () => void refreshOpen()
  window.addEventListener('focus', focus)
  const fs = onFsChanged((paths) => {
    if (paths.some((p) => PLACE_FILES.includes(p))) void refreshPlace()
  })
  return () => {
    clearInterval(timer)
    window.removeEventListener('focus', focus)
    void fs.then((unlisten) => unlisten())
  }
}

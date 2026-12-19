import { invoke } from '@tauri-apps/api/core'
import { inTauri, listenHere, project } from '../lib/ipc'
import { sampleGlb } from './sampleGlb'
import { underRoot } from '../editor/tabs'
import type { Renamed } from '../workspace/types'
import { many, stress } from '../lib/stress'

export type Entry = { name: string; path: string; dir: boolean }
export type FsChanged = { paths: string[] }

const proj = project ?? ''
const inProject = (path: string) => underRoot(path, proj) ?? path

const SAMPLE_TEXT: Record<string, string> = {
  'src/a.luau': `local Players = game:GetService("Players")\n\nlocal PetService = {}\n\nfunction PetService.equip(player: Player, petId: string): boolean\n\tlocal pet = Pets[petId]\n\tif not pet then\n\t\treturn false\n\tend\n\tEquipped[player] = pet\n\treturn true\nend\n\nfor _, player in Players:GetPlayers() do\n\t-- start with the default pet\n\tPetService.equip(player, "Dog")\n\tprint("equipped", player.Name, 12.5)\nend\n\nreturn PetService\n`,
  'src/b.luau': `local Dash = {}\n\nfunction Dash.start(root: BasePart)\n\tlocal velocity = root.CFrame.LookVector * 60\n\troot.AssemblyLinearVelocity = velocity\n\ttask.delay(0.2, function()\n\t\troot.AssemblyLinearVelocity = Vector3.zero\n\tend)\nend\n\nreturn Dash\n`,
  'Workspace/Notes/Shop UI.md': '---\nstatus: In design\nboard: Update 3 · Doing\n---\nShop for the first island. Same layout as the reference, our colors, prices in Robux with the official glyph.\n\n![[shop-reference.png]]\n\n> [!note] Q&A with design\n> Coins -> gems stays out of this update.\n\n### To do\n\n- [x] Pick the 4 starter items\n- [ ] Build the frame and the item grid\n- [ ] Hook the buy buttons to the products\n\n### Prices\n\n| Item        | Kind  | Robux |\n| ----------- | ----- | ----- |\n| Gold pack   | Coins | 49    |\n| Speed boost | Pass  | 99    |\n\nSee [[Rebirth flow]] for what comes after.\n',
  'Workspace/Vault/Rebirth flow.md': '---\nstatus: In design\n---\n#economy #update-3\n\n> [!info]+ Goal\n> The first rebirth lands around minute 20. Players keep pets and lose coins.\n\n### Steps\n\nPlayer reaches the cap, the [[Rebirth shrine]] lights up, and the confirm screen follows the [[Shop UI]] layout. Rewards come from [[Rebirth rewards]].\n\n![[Shop prices#Multipliers]]\n\n### Rewards\n\n> [!warning]+ Watch out\n> Reset the quest log too, or the daily quest skips a day.\n',
  'Workspace/Vault/Economy/Shop prices.md': '# Shop prices\n\nSee [[Rebirth flow]] for the reset rules.\n\n## Multipliers\n\nEach rebirth multiplies coins by 1.5, capped at 25 rebirths. Gems are not affected.\n\n## Gems\n\nGem packs stay out of this update.\n',
  'Workspace/Vault/Ideas.md': '# Ideas\n\n- Ship the [[Rebirth flow]] with the new island\n- A pet that doubles coins after a rebirth\n',
  'Workspace/Vault/Lore/Rebirth shrine.md': 'The rebirth shrine sits on island 3, past the waterfall.\n',
  'README.md': '# Sample project\n\nA short description with a [link](https://example.com), a [local file](src/a.luau) and `inline code`.\n\n## Features\n\n- Equip pets\n- Dash forward\n- Shop screen\n\n```lua\nPetService.equip(player, "Dog")\n```\n\n![Icon](assets/icon.png)\n',
}

const SAMPLE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAAAT0lEQVR42u3PMQEAAAgDoO2fxlTGUdAJ8r08EQIECBAgQIAAAQIECBAgQIAAAQIECBAgQIAAAQIECBAgQIAAAQIECBAgQIAAAQIECBAgQIDAyQK+SgOg1I4wlQAAAABJRU5ErkJggg=='

const SAMPLE_FILES = [...Object.keys(SAMPLE_TEXT), 'src/c.luau', 'src/ui/shop.luau', 'src/ui/hud.luau', 'assets/pet.glb', 'assets/icon.png', 'default.project.json', ...(stress ? many(400, (i) => `deep/level-${i % 8}/nested-folder-${i % 20}/a-very-long-file-name-for-the-tree-${i}.luau`) : [])]

const sampleDir = (path: string): Entry[] => {
  const prefix = path ? `${path}/` : ''
  const seen = new Map<string, Entry>()
  for (const file of SAMPLE_FILES) {
    if (!file.startsWith(prefix)) continue
    const rest = file.slice(prefix.length)
    const slash = rest.indexOf('/')
    const name = slash < 0 ? rest : rest.slice(0, slash)
    seen.set(name, { name, path: prefix + name, dir: slash >= 0 })
  }
  return [...seen.values()].sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))
}

export const fsListDir = (path: string): Promise<Entry[]> =>
  inTauri ? invoke('fs_list_dir', { project: proj, path }) : Promise.resolve(sampleDir(path))

const SAMPLE_SOURCEMAP = JSON.stringify({
  name: 'Sample',
  children: [
    { name: 'ServerScriptService', children: [{ name: 'Pets', filePaths: ['src/a.luau'] }, { name: 'Packages', children: [{ name: 'Promise', filePaths: ['Packages/Promise.luau'] }] }] },
    { name: 'StarterPlayer', children: [{ name: 'StarterPlayerScripts', children: [{ name: 'Dash', filePaths: ['src/b.luau'] }] }] },
  ],
})

export const fsReadText = (path: string): Promise<string> =>
  inTauri ? invoke('fs_read_text', { project: proj, path: inProject(path) }) : Promise.resolve(path === 'sourcemap.json' ? SAMPLE_SOURCEMAP : (SAMPLE_TEXT[inProject(path)] ?? ''))

export const fsWriteText = (path: string, text: string): Promise<void> =>
  inTauri ? invoke('fs_write_text', { project: proj, path: inProject(path), text }) : Promise.resolve(void (SAMPLE_TEXT[inProject(path)] = text))

export const fsReadBytes = (path: string): Promise<string> =>
  inTauri ? invoke('fs_read_bytes', { project: proj, path: inProject(path) }) : Promise.resolve(/\.glb$/i.test(path) ? sampleGlb() : SAMPLE_PNG)

export const fsWriteBytes = (path: string, base64: string): Promise<void> =>
  inTauri ? invoke('fs_write_bytes', { project: proj, path: inProject(path), base64 }) : Promise.resolve()

export const fsCreateFile = (path: string): Promise<void> =>
  inTauri ? invoke('fs_create_file', { project: proj, path }) : Promise.resolve()

export const fsCreateDir = (path: string): Promise<void> =>
  inTauri ? invoke('fs_create_dir', { project: proj, path }) : Promise.resolve()

export const fsRename = (from: string, to: string): Promise<Renamed> =>
  inTauri ? invoke('fs_rename', { project: proj, from, to }) : Promise.resolve({ path: to, links: 0, failed: [] })

export const fsTrash = (path: string): Promise<void> =>
  inTauri ? invoke('fs_trash', { project: proj, path }) : Promise.resolve()

export function absolutePath(path: string) {
  const sep = /Win/.test(navigator.platform) ? '\\' : '/'
  const root = proj.replace(/[\\/]+$/, '')
  return `${root}${sep}${inProject(path).replaceAll('/', sep)}`
}

export const fsReveal = (path: string): Promise<void> =>
  inTauri ? invoke('fs_reveal', { project: proj, path: inProject(path) }) : Promise.resolve()

export const fsListFiles = (): Promise<string[]> =>
  inTauri ? invoke('fs_list_files', { project: proj }) : Promise.resolve(SAMPLE_FILES)

export const onGitChanged = (handler: () => void): Promise<() => void> =>
  inTauri ? listenHere('git:changed', handler) : Promise.resolve(() => {})

const sampleWatchers = new Set<(paths: string[]) => void>()

export const sampleFsChanged = (paths: string[]) => sampleWatchers.forEach((h) => h(paths))

export function onFsChanged(handler: (paths: string[]) => void): Promise<() => void> {
  if (inTauri) return listenHere<FsChanged>('fs:changed', (e) => handler(e.payload.paths))
  sampleWatchers.add(handler)
  return Promise.resolve(() => void sampleWatchers.delete(handler))
}


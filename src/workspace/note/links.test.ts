import { expect, test } from 'vitest'
import { backlinks, byName, candidates, imageExt, linkText, locate, nextAttachment, outgoing, placeOf, plainLine, resolveLink, snippet } from './links'
import { isFileTarget, isNoteTarget } from './schema'
import type { IndexNote } from '../types'

const at = placeOf('Workspace/Vault/Lore/Heroes.md')

test('a note sits in its tool and folder', () => {
  expect(at).toEqual({ tool: 'Workspace/Vault', dir: 'Workspace/Vault/Lore' })
})

test('a bare link looks next to the note, then in attachments, then at the tool root', () => {
  expect(candidates('Islands', at)).toEqual(['Workspace/Vault/Lore/Islands.md', 'Workspace/Vault/attachments/Islands.md', 'Workspace/Vault/Islands.md'])
  expect(candidates('shop.png', at)[1]).toBe('Workspace/Vault/attachments/shop.png')
})

test('a link with a folder is tried from the tool and from Workspace', () => {
  expect(candidates('Vault/References/shop.png', placeOf('Workspace/Notes/Shop UI.md'))).toEqual(['Workspace/Notes/Vault/References/shop.png', 'Workspace/Vault/References/shop.png'])
})

test('Obsidian finds a link by its name anywhere in the vault', () => {
  const paths = ['Vault/Lore/Heroes.md', 'Vault/References/shop-reference.png']
  expect(byName('shop-reference.png', paths)).toBe('Vault/References/shop-reference.png')
  expect(byName('heroes', paths)).toBe('Vault/Lore/Heroes.md')
  expect(byName('Islands', paths)).toBeNull()
})

test('pasted images take the next free number after the note name', () => {
  expect(nextAttachment('Shop UI.md', [])).toBe('Shop UI-1.png')
  expect(nextAttachment('Shop UI.md', ['Shop UI-1.png', 'shop ui-2.png', 'Other-3.png'])).toBe('Shop UI-3.png')
  expect(nextAttachment('Shop UI.md', ['Shop UI-1.png'], imageExt('image/jpeg'))).toBe('Shop UI-1.jpg')
  expect(imageExt('image/png')).toBe('png')
})

test('a dot in a note name is not an extension', () => {
  expect(candidates('Update 3.5', at)[0]).toBe('Workspace/Vault/Lore/Update 3.5.md')
})

test('a link to a script or data file keeps its extension', () => {
  expect(candidates('pets.json', at)[0]).toBe('Workspace/Vault/Lore/pets.json')
  expect(candidates('Shop.luau', at)[0]).toBe('Workspace/Vault/Lore/Shop.luau')
})

test('any extension other than .md is a file, never a note', () => {
  for (const t of ['pet.glb', 'a.fbx', 'brief.docx', 'map.canvas', 'shop.png', 'pets.json', 'Place.rbxlx', 'index.html', 'App.svelte', 'art.psd']) {
    expect(isFileTarget(t)).toBe(true)
    expect(isNoteTarget(t)).toBe(false)
  }
  for (const t of ['Heroes', 'Heroes.md', 'Update 3.5', 'Lore/Islands', 'Dr.Who', 'v1.2 plan', 'Notes.final']) {
    expect(isFileTarget(t)).toBe(false)
    expect(isNoteTarget(t)).toBe(true)
  }
  expect(isNoteTarget('  ')).toBe(false)
})

test('a link to a model or document never becomes a note path', () => {
  expect(candidates('pet.glb', at)).toEqual(['Workspace/Vault/Lore/pet.glb', 'Workspace/Vault/attachments/pet.glb', 'Workspace/Vault/pet.glb'])
  expect(candidates('Models/a.fbx', at).some((p) => p.endsWith('.md'))).toBe(false)
  expect(candidates('Heroes.md', at)[0]).toBe('Workspace/Vault/Lore/Heroes.md')
})

test('a name is tried as written before .md is added', () => {
  expect(byName('pet.glb', ['Vault/pet.glb.md', 'Vault/Models/pet.glb'])).toBe('Vault/Models/pet.glb')
  expect(byName('Dr.Who', ['Vault/Dr.Who.md'])).toBe('Vault/Dr.Who.md')
  expect(byName('pet.glb', ['Vault/Heroes.md'])).toBeNull()
})

const vault = ['Vault/Rebirth flow.md', 'Vault/Lore/Heroes.md', 'Vault/Ideas/Heroes.md', 'Vault/Heroes.md', 'Vault/References/shop.png', 'Vault/Lore/Islands.md', 'Vault/Old/Islands.md']

test('a link resolves by exact path first', () => {
  expect(resolveLink('Lore/Heroes', 'Vault/Rebirth flow.md', vault)).toBe('Vault/Lore/Heroes.md')
  expect(resolveLink('heroes', 'Vault/Lore/Islands.md', vault)).toBe('Vault/Heroes.md')
  expect(resolveLink('Islands', 'Vault/Lore/x.md', vault)).toBe('Vault/Lore/Islands.md')
  expect(resolveLink('../Heroes.md', 'Vault/Lore/x.md', vault)).toBe('Vault/Heroes.md')
})

test('then by a unique name, then by the one nearest to the note', () => {
  expect(resolveLink('shop.png', 'Vault/Rebirth flow.md', vault)).toBe('Vault/References/shop.png')
  expect(resolveLink('Islands', 'Vault/Old/Deep/x.md', vault)).toBe('Vault/Old/Islands.md')
  expect(resolveLink('Islands', 'Vault/Rebirth flow.md', vault)).toBe('Vault/Old/Islands.md')
  expect(resolveLink('Missing', 'Vault/Rebirth flow.md', vault)).toBeNull()
  expect(resolveLink('', 'Vault/Rebirth flow.md', vault)).toBeNull()
})

test('link text is the short name unless another file has it', () => {
  expect(linkText('Vault/Rebirth flow.md', vault)).toBe('Rebirth flow')
  expect(linkText('Vault/References/shop.png', vault)).toBe('shop.png')
  expect(linkText('Vault/Lore/Heroes.md', vault)).toBe('Lore/Heroes')
})

const index: IndexNote[] = [
  { path: 'Vault/Rebirth flow.md', name: 'Rebirth flow', links: [{ target: 'Lore/Heroes', line: 2, embed: false }, { target: 'Missing', line: 4, embed: false }], tags: [] },
  { path: 'Vault/Lore/Islands.md', name: 'Islands', links: [{ target: 'Heroes', line: 1, embed: false }, { target: 'Rebirth flow', line: 7, embed: true }], tags: [] },
  { path: 'Vault/Lore/Heroes.md', name: 'Heroes', links: [], tags: [] },
]

test('backlinks list every note and line that points at a note', () => {
  expect(backlinks(index, 'Vault/Lore/Heroes.md')).toEqual([{ from: 'Vault/Rebirth flow.md', line: 2 }, { from: 'Vault/Lore/Islands.md', line: 1 }])
  expect(backlinks(index, 'Vault/Rebirth flow.md')).toEqual([{ from: 'Vault/Lore/Islands.md', line: 7 }])
})

test('outgoing links say where they land', () => {
  expect(outgoing(index, 'Vault/Rebirth flow.md')).toEqual([{ target: 'Lore/Heroes', resolved: 'Vault/Lore/Heroes.md' }, { target: 'Missing', resolved: null }])
  expect(outgoing(index, 'Vault/Nope.md')).toEqual([])
})

test('a link the index does not know yet is still found on disk', async () => {
  const disk = new Set(['Workspace/Vault/Lore/Fresh.md'])
  const read = (p: string) => (disk.has(p) ? Promise.resolve('') : Promise.reject(new Error('missing')))
  const list = () => Promise.resolve(['Vault/References/new-1.png'])
  const index = { from: 'Vault/Lore/Heroes.md', files: ['Vault/Lore/Heroes.md', 'Vault/Islands.md'] }
  expect(await locate('Islands', at, read, list, index)).toBe('Workspace/Vault/Islands.md')
  expect(await locate('Fresh', at, read, list, index)).toBe('Workspace/Vault/Lore/Fresh.md')
  expect(await locate('new-1.png', at, read, list, index)).toBe('Workspace/Vault/References/new-1.png')
  expect(await locate('Nowhere', at, read, list, index)).toBeNull()
})

test('a backlink snippet drops the list marker and marks the links to this note', () => {
  const self = (t: string) => t.toLowerCase() === 'rebirth flow'
  expect(snippet('- [ ] ship the [[Rebirth flow|flow]] with [[Shop UI]] ', self)).toEqual([
    { text: 'ship the ', on: false },
    { text: 'flow', on: true },
    { text: ' with ', on: false },
    { text: 'Shop UI', on: false },
  ])
  expect(snippet('## See ![[Rebirth flow#Steps]]', self)).toEqual([
    { text: 'See ', on: false },
    { text: 'Rebirth flow#Steps', on: true },
  ])
})

test('a search hit reads as plain text: no list marker, links by label', () => {
  expect(plainLine('  - [x] Ship the [[Rebirth flow|flow]] and ![[Shop UI#Prices]] ')).toBe('Ship the flow and Shop UI#Prices')
  expect(plainLine('> The first rebirth')).toBe('The first rebirth')
})

test('a dotted note name resolves to a note path', () => {
  expect(candidates('Dr.Who', at)[0]).toBe('Workspace/Vault/Lore/Dr.Who.md')
  expect(candidates('pet.glb', at)[0]).toBe('Workspace/Vault/Lore/pet.glb')
})

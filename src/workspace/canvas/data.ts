import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../../lib/ipc'
import { fsListDir, fsReadBytes, fsReadText } from '../../files/fs'
import { boardRead, canvasRead, canvasWrite, type Board, type Canvas, type CanvasNode } from '../formats'
import { spaceList } from '../ipc'
import type { SpaceItem } from '../types'
import { IMAGE } from './model'

const SHOP_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="440" height="300" viewBox="0 0 440 300"><rect width="440" height="300" rx="10" fill="#241d2e"/><rect x="14" y="14" width="412" height="30" rx="6" fill="#3a2f4a"/><text x="28" y="34" font-family="sans-serif" font-size="13" font-weight="600" fill="#f2d27a">SHOP</text>${['#e9b440', '#5bbbe0', '#e46a6a', '#8ad07a'].map((c, i) => `<rect x="${14 + i * 106}" y="56" width="94" height="94" rx="8" fill="#352a45"/><circle cx="${61 + i * 106}" cy="103" r="22" fill="${c}"/>`).join('')}<rect x="14" y="162" width="200" height="34" rx="6" fill="#4bb06a"/><rect x="226" y="162" width="200" height="34" rx="6" fill="#e0a23a"/></svg>`

const preview = {
  canvas: {
    nodes: [
      { id: 'g1', type: 'group', x: 0, y: 0, width: 420, height: 300, label: 'Reference' },
      { id: 'n1', type: 'file', file: 'Vault/References/shop-reference.png', x: 20, y: 20, width: 240, height: 196 },
      { id: 'n2', type: 'text', text: 'Keep the gold bar on top, our font', color: '3', x: 280, y: 28, width: 124, height: 96 },
      { id: 'n3', type: 'text', text: 'Buttons bigger on mobile', color: '3', x: 280, y: 144, width: 124, height: 84 },
      { id: 'n4', type: 'file', file: 'Notes/Shop UI.md', x: 470, y: 54, width: 200, height: 120 },
      { id: 'n5', type: 'file', file: 'Kanban/Update 3.md', subpath: '#^k3f9a2', x: 470, y: 244, width: 200, height: 96 },
      { id: 'n6', type: 'text', text: '# Buy flow\nTap item, confirm, prompt purchase, show reward', x: 720, y: 144, width: 170, height: 120 },
      { id: 'n7', type: 'link', url: 'https://create.roblox.com/docs/production/monetization', x: 720, y: 300, width: 200, height: 72 },
      { id: 'n8', type: 'text', text: 'Text colored in Obsidian', color: '4', x: 470, y: 380, width: 200, height: 64 },
      { id: 'n10', type: 'text', text: '# Shop launch\n\n- [x] Item grid\n- [x] Buy buttons\n- [ ] Receipt handler\n- [ ] Test on a phone', x: 940, y: 54, width: 260, height: 150 },
      { id: 'n11', type: 'text', text: '# Price label\n\n```luau\nlocal ROBUX = utf8.char(0xE002)\nlocal function label(price)\n  return ROBUX .. \" \" .. tostring(price)\nend\n```', x: 940, y: 234, width: 360, height: 190 },
      { id: 'n12', type: 'text', text: '# Prices\n\n| Item | Kind | Robux |\n|---|---|--:|\n| Gold pack | Coins | 49 |\n| Speed boost | Pass | 99 |\n| Lucky egg | Egg | 149 |', x: 1240, y: 54, width: 300, height: 170 },
      { id: 'n13', type: 'text', text: '> [!warning] Paid eggs\n> Show the odds for every pet before buying. See [[Shop UI]], [[Egg odds]] and #monetization.', x: 1330, y: 254, width: 300, height: 130 },
      { id: 'n9', type: 'drawing', strokes: [], x: 720, y: 400, width: 200, height: 72 } as unknown as CanvasNode,
    ],
    edges: [
      { id: 'e1', fromNode: 'g1', fromSide: 'right', toNode: 'n4', toSide: 'left' },
      { id: 'e2', fromNode: 'n4', fromSide: 'bottom', toNode: 'n5', toSide: 'top' },
      { id: 'e3', fromNode: 'n4', fromSide: 'right', toNode: 'n6', toSide: 'left', label: 'flow' },
    ],
  } as Canvas,
  notes: {
    'Notes/Shop UI.md': '# Shop UI\n\nShop for the first island. Same layout as the reference, gold bar on top and four item tiles.\n',
    'Notes/Rebirth flow.md': '# Rebirth flow\n\nWhat the player keeps after a rebirth.\n',
  } as Record<string, string>,
  board: {
    frontmatter: '',
    settings: '',
    eol: '\n',
    finalNewline: true,
    columns: [
      { id: 'c1', title: 'To do', head: [], tail: [], cards: [{ id: 'p0a8d1', text: 'Daily reward popup #ui', done: false, tags: ['ui'], links: [], chat: null, byAgent: false }] },
      { id: 'c2', title: 'Doing', head: [], tail: [], cards: [{ id: 'k3f9a2', text: 'Shop UI #ui [[Shop UI]]', done: false, tags: ['ui'], links: ['Shop UI'], chat: 'c-sample-2', byAgent: false }] },
      { id: 'c3', title: 'Done', head: [], tail: [], cards: [] },
    ],
  } as Board,
}

export const readCanvas = (path: string): Promise<Canvas> => (inTauri ? canvasRead(path) : Promise.resolve(structuredClone(preview.canvas)))

export const writeCanvas = (path: string, canvas: Canvas, base: Canvas): Promise<void> => (inTauri ? canvasWrite(path, canvas, base) : Promise.resolve())

export const readNote = (file: string): Promise<string> => (inTauri ? fsReadText(`Workspace/${file}`) : Promise.resolve(preview.notes[file] ?? ''))

export const readBoard = (file: string): Promise<Board> => (inTauri ? boardRead(file) : Promise.resolve(structuredClone(preview.board)))

const MIME: Record<string, string> = { jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp', svg: 'image/svg+xml' }

export async function readImage(file: string): Promise<string> {
  if (!inTauri) return `data:image/svg+xml,${encodeURIComponent(SHOP_SVG)}`
  const ext = file.slice(file.lastIndexOf('.') + 1).toLowerCase()
  return `data:${MIME[ext] ?? 'image/png'};base64,${await fsReadBytes(`Workspace/${file}`)}`
}

export const attachImage = (source: string): Promise<string> =>
  inTauri ? invoke('canvas_attach', { project: project ?? '', source }) : Promise.resolve(`Canvas/attachments/${source.slice(source.search(/[^\\/]*$/))}`)

export const listFiles = async (): Promise<SpaceItem[]> => {
  const lists = await Promise.all((['vault', 'notes', 'kanban'] as const).map((t) => spaceList(t).catch(() => [])))
  return lists.flat().filter((i) => !i.dir)
}

const ATTACHMENTS = ['Notes/attachments', 'Canvas/attachments']

export async function listAttachedImages(): Promise<string[]> {
  const lists = await Promise.all(ATTACHMENTS.map(async (dir) => (await fsListDir(`Workspace/${dir}`).catch(() => [])).filter((e) => !e.dir && IMAGE.test(e.name)).map((e) => `${dir}/${e.name}`)))
  return lists.flat()
}

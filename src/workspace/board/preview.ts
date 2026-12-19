import type { Board, Card } from '../formats'
import { many, stress } from '../../lib/stress'

const card = (id: string, text: string, extra: Partial<Card> = {}): Card => ({ id, text, done: false, tags: [], links: [], chat: null, byAgent: false, mark: ' ', trail: '', ...extra })

export const previewBoard = (): Board => ({
  frontmatter: '---\n\nkanban-plugin: board\n\n---\n',
  settings: '',
  eol: '\n',
  finalNewline: true,
  columns: [
    {
      id: 'todo01',
      title: 'To do',
      head: [],
      tail: [],
      cards: [
        card('r1b7t0', 'Rebirth button on the HUD #ui [[Rebirth flow]]', { tags: ['ui'], links: ['Rebirth flow'] }),
        card('i5l4nd', 'Second island portal #map', { tags: ['map'] }),
        card('p3tlag', 'Pet follow lag on mobile #bug', { tags: ['bug'], byAgent: true }),
        ...(stress ? many(40, (i) => card(`st${i}`, `Card ${i + 1}: a long task title that has to wrap inside the column #ui [[Rebirth flow]]`, { tags: ['ui'], links: ['Rebirth flow'] })) : []),
      ],
    },
    {
      id: 'doing1',
      title: 'Doing',
      head: [],
      tail: [],
      cards: [card('sh0p01', 'Shop UI #ui [[Shop UI]] ![[shop-reference.png]]', { tags: ['ui'], links: ['Shop UI'], chat: 'c-sample-2' })],
    },
    { id: 'review', title: 'Review', head: [], tail: [], cards: [card('d41ly1', 'Daily login reward #economy', { tags: ['economy'] })] },
    {
      id: 'done01',
      title: 'Done',
      head: [],
      tail: [],
      cards: [card('c01nct', 'Coin counter', { done: true, mark: 'x' }), card('spr1nt', 'Sprint ability', { done: true, mark: 'x' })],
    },
  ],
})

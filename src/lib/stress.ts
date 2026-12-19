import type { Attachment } from '../chat/types'

const query = typeof window !== 'undefined' && !('__TAURI_INTERNALS__' in window) ? new URLSearchParams(location.search) : null

export const stress = query?.get('stress') === '1'
export const attach = query?.get('attach') === '1'

export const many = <T>(count: number, make: (i: number) => T): T[] => Array.from({ length: count }, (_, i) => make(i))

const TITLES = ['Rebalance the pet egg odds so legendary drops feel earned', 'Fix the leaderboard sorting when two players tie on score', 'Mobile layout for the shop window with long item names', 'Why does the dash cancel when the player lands on a moving platform']

export const stressTitle = (i: number) => `${i + 1}. ${TITLES[i % TITLES.length]}`

export const stressAttachments: Attachment[] = many(15, (i) => ({
  name: i % 2 ? `screenshot-of-the-shop-window-${i + 1}.png` : `a-very-long-reference-file-name-${i + 1}.pdf`,
  path: `D:/Games/ObbyRun/refs/${i % 2 ? `screenshot-of-the-shop-window-${i + 1}.png` : `a-very-long-reference-file-name-${i + 1}.pdf`}`,
  image: i % 2 === 1,
}))

export const stressText = (): string => {
  const words = 'the pet follows the player across the island and the shop keeps every price in sync with the product list'.split(' ')
  const body = many(3000, (i) => words[i % words.length]).join(' ')
  const path = 'D:/Games/ObbyRun/src/server/services/economy/rebirth/RebirthMultiplierCalculatorWithAVeryLongName.luau'
  const url = 'https://example.com/docs/a/very/long/path/without/any/break/that/keeps/going/and/going/and/going/forever/index.html?token=abcdefghijklmnopqrstuvwxyz0123456789'
  const table = ['| a | b | c | d | e | f | g | h |', '| - | - | - | - | - | - | - | - |', ...many(4, (r) => `| ${many(8, (c) => `cell ${r}-${c} with some text`).join(' | ')} |`)].join('\n')
  return `${body.slice(0, 1200)}\n\n\`${path}\`\n\n${url}\n\n${table}\n\n${body}`
}

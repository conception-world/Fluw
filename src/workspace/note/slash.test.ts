import { expect, test } from 'vitest'
import { linkInsert, linkQuery } from './slash'

test('a pipe in the query starts the alias', () => {
  expect(linkQuery('sho')).toEqual({ name: 'sho', alias: '' })
  expect(linkQuery('shop|the shop')).toEqual({ name: 'shop', alias: '|the shop' })
})

test('picking a link replaces [[query and keeps an embed bang and the alias', () => {
  expect(linkInsert({ from: 10, to: 15 }, ' ', 'Shop UI', '')).toEqual({ from: 10, to: 15, raw: '[[Shop UI]]' })
  expect(linkInsert({ from: 10, to: 20 }, '!', 'shop.png', '|ref')).toEqual({ from: 9, to: 20, raw: '![[shop.png|ref]]' })
})

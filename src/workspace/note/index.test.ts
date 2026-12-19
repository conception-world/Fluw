import { expect, test } from 'vitest'
import { serial } from './index.svelte'

test('reloads run one at a time and calls made meanwhile become one more run', async () => {
  let runs = 0
  let live = 0
  let most = 0
  const gates: (() => void)[] = []
  const run = serial(async () => {
    runs++
    live++
    most = Math.max(most, live)
    await new Promise<void>((ok) => gates.push(ok))
    live--
  })
  const first = run()
  void run()
  void run()
  void run()
  expect(runs).toBe(1)
  gates.shift()!()
  await new Promise((ok) => setTimeout(ok))
  expect(runs).toBe(2)
  gates.shift()!()
  await first
  expect(runs).toBe(2)
  expect(most).toBe(1)
  void run()
  expect(runs).toBe(3)
  gates.shift()!()
})

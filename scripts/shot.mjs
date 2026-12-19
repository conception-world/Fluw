import { chromium } from 'playwright-core'

const [, , url, out, width = '1440', height = '900'] = process.argv
const browser = await chromium.launch({ channel: 'msedge' })
const page = await browser.newPage({ viewport: { width: Number(width), height: Number(height) } })
await page.goto(url)
await page.waitForTimeout(800)
await page.screenshot({ path: out })
await browser.close()

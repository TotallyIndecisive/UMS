import { checkSupport } from './support.mjs'
import { testMotion } from './motion.mjs'
import { testBatch } from './batch.mjs'
import { chromium } from 'playwright'
import { createServer } from 'vite'
import assert from 'node:assert/strict'

const server = await createServer({ mode: 'android-mock', server: { host: '127.0.0.1', port: 0 } })
let browser
try {
  await server.listen()
  browser = await chromium.launch({ channel: 'chrome' })
  const page = await browser.newPage({ isMobile: true, hasTouch: true, reducedMotion: 'reduce' })
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(server.resolvedUrls.local[0])
  await page.waitForSelector('.card')
  const tap = (selector) => page.locator(selector).first().tap()
  const check = async (name) => {
    await page.evaluate(() => document.fonts.ready)
    if (process.env.UMS_SCREENSHOTS)
      await page.screenshot({ path: process.env.UMS_SCREENSHOTS + '/' + name + '.png' })
    const overflow = await page.evaluate(() =>
      [
        ...document.querySelectorAll(
          'html,main,.switcher,.column,.feed,.prefHead,#sections,.nav,.dock,.grid,.card,dialog,form,.editor section,.prefCard,.range,.toolbar,.amounts,.stats',
        ),
      ]
        .filter((el) => el.scrollWidth > el.clientWidth + 2)
        .map((el) => [el.className || el.tagName, el.scrollWidth, el.clientWidth]),
    )
    assert.deepEqual(overflow, [], name + ' ' + JSON.stringify(overflow))
  }
  for (const [width, height] of [
    [601, 1006],
    [1006, 601],
    [320, 640],
    [360, 800],
    [412, 915],
    [540, 1170],
    [720, 1280],
    [800, 360],
    [1280, 800],
  ]) {
    await page.setViewportSize({ width, height })
    await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }))
    await check('library-' + width)
    await checkSupport(page)
    await tap('.card')
    await check('editor-' + width)
    await page.goBack()
    await page.waitForSelector('dialog', { state: 'hidden' })
    await tap('#settings')
    await check('prefs-' + width)
    await tap('#sections a:has-text("Sync")')
    await check('sync-' + width)
    await tap('#device')
    await page.waitForSelector('.dashboard .feed')
    await check('device-' + width)
    await tap('.switcher .pill')
    await check('connection-' + width)
    await page.goBack()
    await page.waitForSelector('.deviceDialog', { state: 'hidden' })
    await page.waitForSelector('.dashboard')
    await tap('.dock button')
    await page.waitForSelector('#library')
  }
  await page.setViewportSize({ width: 360, height: 740 })
  await tap('#device')
  await page.waitForSelector('.viewer input[type=range]')
  await testMotion(page)
  await tap('.viewer .expand')
  await page.waitForSelector('.viewer.expanded')
  await page.setViewportSize({ width: 800, height: 360 })
  await check('expanded-model')
  await tap('.viewer button:has-text("Built-in")')
  await page.waitForSelector('.expanded .video')
  await page.goBack()
  await page.waitForSelector('.viewer:not(.expanded)')
  await page.setViewportSize({ width: 360, height: 740 })
  await tap('#settings')
  await tap('#sections a:has-text("Cameras")')
  for (const n of [0, 1]) {
    await page.locator('button:has-text("Add camera")').nth(n).tap()
    for (const [name, value] of Object.entries({
      cameraIp: '192.168.1.' + (70 + n),
      cameraUser: 'test',
      cameraPassword: 'test',
    }))
      await page.fill('[name=' + name + ']', value)
    await check('camera-settings-' + n)
    await tap('button:has-text("Save camera")')
    await page.waitForSelector('.cameraRow:has-text("192.168.1.' + (70 + n) + '")')
  }
  await tap('.cameraRow:has-text("cam[2]") button:has-text("View")')
  await page.waitForSelector('.viewer .video')
  await tap('[aria-label="Previous device"]')
  await page.waitForSelector('.viewer input[type=range]')
  await tap('.dashboard .feed')
  await tap('.options .feed:has-text("Tropical Blue")')
  await page.waitForSelector('.syncNote.confirmed')
  await tap('[aria-label="Next device"]')
  await tap('.feed:has-text("AMS 2 Pro · A1")')
  await tap('.options .feed:has-text("Tropical Blue")')
  await page.waitForSelector('.syncNote.confirmed')
  await tap('.feed:has-text("AMS 2 Pro · A2")')
  await tap('.options .feed:has-text("Signal Lime")')
  await page.waitForSelector('.syncNote:has-text("empty")')
  await tap('#settings')
  await tap('#sections a:has-text("Bambu Cloud")')
  await tap('button:has-text("Connect Cloud printer")')
  await page.fill('.deviceDialog input[type=password]', 'mock-token')
  await tap('button:has-text("Find account printers")')
  await page.waitForSelector('option:has-text("Studio")', { state: 'attached' })
  await tap('.deviceDialog .close')
  await page.waitForFunction(() => history.state?.tab)
  await tap('.dock button')
  await page.waitForSelector('#library')
  await tap('#add')
  await page.fill('[name=name]', 'Lime test')
  await page.fill('[name=remaining]', '420')
  await tap('form .primary')
  await tap('.card:has-text("Lime test")')
  await tap('button:has-text("Duplicate")')
  const copy = '.card:has-text("Lime test (2)")'
  await tap(copy)
  await page.fill('[name=remaining]', '0')
  await tap('form .primary')
  await tap(copy)
  await tap('.manage button:has-text("Archive")')
  await tap(copy)
  await tap('.manage button:has-text("Restore")')
  await tap('#settings')
  await page.selectOption('#currency', 'EUR')
  await page.waitForFunction(() => document.querySelector('.stats').textContent.includes('€'))
  await page.goBack()
  await tap('#layout')
  await tap('#theme')
  await page.waitForSelector('.dark .list .card')
  await page.reload()
  await page.waitForSelector('.dark .list .card')
  await check('list-dark')
  await page.fill('input[type=search]', 'Lime test')
  assert.equal(await page.locator('.card').count(), 2)
  await testBatch(page)
  assert.deepEqual(errors, [])
  console.log('Android library and device checks passed on nine portrait and landscape viewports')
} finally {
  await browser?.close()
  await server.close()
}

import QRCode from 'qrcode'
import assert from 'node:assert/strict'
export async function testBatch(page) {
  await page.click('#batch')
  const dialog = page.locator('.bulk')
  const add = async (code) => {
    await dialog.getByLabel('Product code').fill(code)
    await dialog.getByText('Add code').click()
  }
  // Feed repeated frames through the actual camera decoder without hardware.
  await page.evaluate(
    async (url) => {
      const img = new Image()
      img.src = url
      await img.decode()
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = 360
      const draw = () => canvas.getContext('2d').drawImage(img, 0, 0)
      navigator.mediaDevices.getUserMedia = async () => {
        const stream = canvas.captureStream(10)
        const timer = setInterval(() => {
          if (stream.active) draw()
          else clearInterval(timer)
        }, 90)
        return stream
      }
    },
    await QRCode.toDataURL('6937285500663', { width: 360 }),
  )
  await dialog.getByText('Scan continuously').click()
  await dialog.getByText('Re-arm', { exact: true }).waitFor({ timeout: 15000 })
  await page.waitForTimeout(700)
  await dialog.getByText('Stop camera').click()
  assert.equal(await dialog.getByLabel('Quantity').inputValue(), '1')
  await add('6937285500663')
  assert.equal(await dialog.locator('article').count(), 1)
  assert.equal(await dialog.getByLabel('Quantity').inputValue(), '2')
  await dialog.getByText('Undo last scan').click()
  await dialog.getByLabel('Quantity').fill('3')
  await dialog.getByLabel('Spool name').fill('Test rolls')
  await dialog.getByLabel('Pricing').selectOption('total')
  await dialog.getByRole('spinbutton', { name: /Order total/ }).fill('20')
  await page.locator('dialog[open] .close').first().click()
  await page.waitForSelector('.bulk', { state: 'hidden' })
  await page.click('#batch')
  await dialog.getByText('Review batch').click()
  await dialog.getByText('Test rolls (3)').waitFor()
  await dialog.getByText('Save 3 spools').click()
  await page.waitForSelector('.bulk', { state: 'hidden' })
  const state = await page.evaluate(() => JSON.parse(localStorage.getItem('ums-v1-mock')))
  const rolls = state.spools.filter((s) => s.name.startsWith('Test rolls'))
  assert.equal(new Set(rolls.map((s) => s.id)).size, 3)
  assert.equal(
    rolls.reduce((n, s) => n + s.cost, 0),
    2000,
  )
  await page.click('#batch')
  assert.equal(await dialog.locator('article').count(), 0)
  await add('6937285500663')
  await dialog.getByText(/My catalogue/).waitFor()
  await page.locator('dialog[open] .close').first().click()
}

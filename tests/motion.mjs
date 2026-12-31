import assert from 'node:assert/strict'
export async function testMotion(page) {
  const bar = page.locator('.dashboard .motionBar')
  const load = bar.getByRole('button', { name: 'Load', exact: true })
  const unload = bar.getByRole('button', { name: 'Unload', exact: true })
  const popup = page.locator('.deviceDialog[open]')
  const spool = popup.getByLabel('Library spool')
  async function select(name) {
    const id = await spool.locator('option', { hasText: name }).getAttribute('value')
    await spool.selectOption(id)
    return id
  }
  async function close() {
    await popup.locator('.close').click()
    await popup.waitFor({ state: 'hidden' })
  }
  await load.click()
  assert.ok(await unload.isDisabled())
  await select('Tropical Blue')
  await popup.getByText('Start load').click()
  await popup.getByText('Filament loaded', { exact: true }).waitFor()
  await close()
  assert.ok(await load.isDisabled())
  await unload.click()
  await popup.getByText('Start unload').click()
  await popup.getByText('Unloading…', { exact: true }).waitFor()
  await popup.getByLabel('Choose the next spool').check()
  const id = await select('Signal Lime')
  await popup.getByText(/Review load/).click()
  assert.equal(await spool.inputValue(), id)
  assert.ok(await popup.getByText('Start load').isEnabled())
  assert.ok(await popup.evaluate((el) => el.scrollWidth <= el.clientWidth + 1))
  await close()
  assert.ok(await load.isEnabled())
  assert.ok(await unload.isDisabled())
  await page.locator('[aria-label="Next device"]').click()
  await page.waitForSelector('.dashboard .feed:has-text("AMS 2 Pro")')
  assert.equal(await bar.count(), 0)
  await page.locator('[aria-label="Previous device"]').click()
  await load.waitFor()
}

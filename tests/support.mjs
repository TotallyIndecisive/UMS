import assert from 'node:assert/strict'

export async function checkSupport(page) {
  const button = page.locator('#kofi')
  const state = await button.evaluate((el) => {
    const bounds = el.getBoundingClientRect()
    const theme = el.nextElementSibling
    const image = el.querySelector('img')
    const style = getComputedStyle(el)
    return {
      adjacent: theme.id === 'theme' && bounds.right <= theme.getBoundingClientRect().left,
      visible: el.contains(
        document.elementFromPoint(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2),
      ),
      local:
        image.naturalWidth > 0 &&
        (image.src.startsWith(location.origin + '/') || image.src.startsWith('data:')),
      round: bounds.width === bounds.height && style.borderRadius === '50%',
      background: style.backgroundColor,
    }
  })
  assert.deepEqual(state, {
    adjacent: true,
    visible: true,
    local: true,
    round: true,
    background: 'rgb(228, 242, 34)',
  })
  await page.evaluate(() => {
    window.originalOpen = window.open
    window.open = (...args) => {
      window.supportArgs = args
    }
  })
  await button.click()
  const args = await page.evaluate(() => {
    window.open = window.originalOpen
    const args = window.supportArgs
    delete window.originalOpen
    delete window.supportArgs
    return args
  })
  assert.deepEqual(args, [
    'https://ko-fi.com/totallyindecisive#payment-widget',
    '_blank',
    'noopener,noreferrer',
  ])
}

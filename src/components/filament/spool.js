// Draw the barrel back to front along its axis. The projected circles
// become narrower as the viewer turns the spool towards its edge.
export function drawSpool(canvas, color, turn = 0, tilt = -0.48, fill = 1) {
  const ctx = canvas.getContext('2d'),
    size = (canvas.width = canvas.height = 600)
  ctx.scale(size / 400, size / 400)
  ctx.translate(200, 200)
  ctx.rotate(tilt)
  const ratio = 0.51 + turn * 0.23,
    half = 79 * Math.sqrt(1 - ratio ** 2)
  const gradient = (a, b, c, d, colors) => {
    const g = ctx.createLinearGradient(a, b, c, d)
    colors.forEach((v, i) => g.addColorStop(i / (colors.length - 1), v))
    return g
  }
  const shade = (n) =>
    'rgb(' +
    color
      .slice(1)
      .match(/../g)
      .map((x) => Math.round(n > 1 ? 255 - (255 - parseInt(x, 16)) * (2 - n) : parseInt(x, 16) * n))
      .join(',') +
    ')'
  const metal = gradient(0, -137, 0, 137, [
    '#777778',
    '#28282a',
    '#454548',
    '#141415',
    '#080809',
    '#303031',
  ])
  const plastic = gradient(-75, -110, 70, 116, [
    '#47474a',
    '#29292b',
    '#171719',
    '#232325',
    '#0b0b0d',
  ])
  function circle(x, y, r, f, line, w = 1) {
    ctx.beginPath()
    ctx.ellipse(x, y, r * ratio, r, 0, 0, Math.PI * 2)
    if (f) {
      ctx.fillStyle = f
      ctx.fill()
    }
    if (line) {
      ctx.strokeStyle = line
      ctx.lineWidth = w
      ctx.stroke()
    }
  }
  function flange(x, front) {
    for (let i = 10; i > 0; i--) circle(x + i, 0, 140, metal)
    circle(x, 0, 140, plastic, '#525255', 0.9)
    if (!front) return
    circle(x, 0, 133, null, '#111', 3)
    circle(x, 0, 131, null, '#49494b', 1)
    ctx.save()
    ctx.translate(x, 0)
    ctx.scale(ratio, 1)
    for (let i = 0; i < 48; i++) {
      ctx.rotate(Math.PI / 24)
      for (const [r, len] of [
        [110, 27],
        [77, 23],
      ]) {
        if (r === 77 && i % 2 === 0) continue
        ctx.beginPath()
        if (ctx.roundRect) ctx.roundRect(-3.6, r - len / 2, 7.2, len, 3.6)
        else ctx.rect(-3.6, r - len / 2, 7.2, len)
        ctx.strokeStyle = '#505052'
        ctx.lineWidth = 1.3
        ctx.stroke()
        ctx.fillStyle = '#080809'
        ctx.fill()
        ctx.fillStyle = shade(0.68)
        ctx.fillRect(-2, r - len / 2 + 3, 2, len - 6)
      }
    }
    ctx.restore()
    circle(x, 0, 58, '#1a1a1c', '#414143', 1)
    circle(x, 0, 50, null, '#070708', 3)
    circle(x, 0, 42, '#070709', '#555558', 2)
    circle(x + 3, 0, 37, gradient(0, -37, 0, 37, ['#050506', '#121213', '#3c3c40']))
    circle(x + 10, 0, 33, '#080809')
  }
  flange(half, false)
  const r = 87 + 42 * Math.sqrt(fill)
  const silk = gradient(
    0,
    -r,
    0,
    r,
    [0.63, 0.99, 1.29, 1.05, 1, 0.88, 0.69, 0.48, 0.28, 0.42].map(shade),
  )
  for (let x = half; x >= -half; x -= 0.68) circle(x, 0, r, silk)
  for (let x = half; x >= -half; x -= 2.15) {
    ctx.beginPath()
    ctx.ellipse(x, 0, r * ratio, r, 0, -Math.PI / 2, Math.PI / 2)
    ctx.strokeStyle = '#00000026'
    ctx.lineWidth = 0.63
    ctx.stroke()
  }
  flange(-half, true)
}

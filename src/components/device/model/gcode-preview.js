// Turns sliced G-code into a compact, layer-by-layer description of every
// extrusion, for the live 3D print preview on the Device page.
//
// Output (see encodePreview):
//   meta: { layers: [{ z, h, start, count, len }], bbox, tools, segments, ... }
//   bin:  Int16 × 6 per segment: x0, y0, x1, y1 (0.01 mm, relative to the bbox
//         centre), layer (1-based, as the printer reports layer_num), and
//         (tool << 8 | frac), where frac 0–255 is how far through its layer the
//         segment is printed (so the browser can grow a layer smoothly).
//
// Bambu Studio marks layers with "; CHANGE_LAYER" / "; Z_HEIGHT:" /
// "; LAYER_HEIGHT:" comments; other slicers' G-code falls back to detecting a
// new layer when extrusion starts at a new height. Arcs (G2/G3, Bambu Studio's
// "arc fitting") are split into short straight pieces. Everything before the
// first layer (the purge line) is left out.
//
// Big prints are simplified to stay under a segment budget: first by merging
// nearly straight runs (Ramer–Douglas–Peucker with a growing tolerance), then,
// if still too many, by dropping the shortest pieces.

const SCALE = 100 // 0.01 mm per unit in the binary
export const DEFAULT_BUDGET = 400_000

function parseWords(line, out) {
  // out: object reused between calls; sets X Y Z E I J R (NaN when absent)
  out.X = out.Y = out.Z = out.E = out.I = out.J = out.R = NaN
  const n = line.length
  let i = 0
  while (i < n) {
    const c = line.charCodeAt(i)
    if (c === 59) break // ';' comment
    // letters X Y Z E I J R (upper case only, as slicers write them)
    if (c === 88 || c === 89 || c === 90 || c === 69 || c === 73 || c === 74 || c === 82) {
      let j = i + 1
      while (j < n) {
        const d = line.charCodeAt(j)
        if ((d >= 48 && d <= 57) || d === 46 || d === 45 || d === 43 || d === 101) j++
        else break
      }
      const v = Number(line.slice(i + 1, j))
      out[String.fromCharCode(c)] = v
      i = j
    } else i++
  }
  return out
}

// Reads G-code bytes and returns the extrusion paths per layer.
export function extractPaths(bytes) {
  const layers = [] // { z, h, paths: [{ tool, pts: number[] }] }
  let layer = null
  let commentLayers = false
  let tool = 0
  let x = 0,
    y = 0,
    z = 0,
    e = 0
  let absXYZ = true,
    relE = true
  let path = null // current open path (contiguous extrusion, same tool + layer)
  const w = {}
  const td = new TextDecoder('latin1')

  const newLayer = (zv) => {
    path = null
    layer = { z: zv, h: null, paths: [] }
    layers.push(layer)
  }
  const addPoint = (px, py) => {
    if (!path) {
      path = { tool, pts: [x, y] }
      layer.paths.push(path)
    }
    path.pts.push(px, py)
  }

  const n = bytes.length
  let start = 0
  while (start < n) {
    let end = bytes.indexOf(10, start)
    if (end === -1) end = n
    // skip leading spaces
    let s = start
    while (s < end && (bytes[s] === 32 || bytes[s] === 9)) s++
    const c0 = bytes[s]
    if (c0 === 71 || c0 === 84 || c0 === 77 || c0 === 59) {
      const line = td.decode(bytes.subarray(s, end))
      if (c0 === 59) {
        // ; comments
        if (line.startsWith('; CHANGE_LAYER')) {
          // the slicer marks layers: anything guessed before the first one (purge line) goes
          if (!commentLayers) layers.length = 0
          commentLayers = true
          newLayer(null)
        } else if (layer && line.startsWith('; Z_HEIGHT:')) layer.z = Number(line.slice(11))
        else if (layer && line.startsWith('; LAYER_HEIGHT:')) layer.h = Number(line.slice(15))
      } else if (c0 === 84) {
        // T<n> tool change (T255 / T1000 etc. are not real tools)
        const t = parseInt(line.slice(1), 10)
        if (t >= 0 && t < 16) {
          tool = t
          path = null
        }
      } else if (c0 === 77) {
        if (line.startsWith('M82')) relE = false
        else if (line.startsWith('M83')) relE = true
      } else {
        // G…
        const g = parseInt(line.slice(1), 10)
        if (g === 90) absXYZ = true
        else if (g === 91) absXYZ = false
        else if (g === 92) {
          parseWords(line, w)
          if (!Number.isNaN(w.E)) e = w.E
          if (!Number.isNaN(w.X)) x = w.X
          if (!Number.isNaN(w.Y)) y = w.Y
          if (!Number.isNaN(w.Z)) z = w.Z
        } else if (g === 0 || g === 1 || g === 2 || g === 3) {
          parseWords(line, w)
          const nx = Number.isNaN(w.X) ? x : absXYZ ? w.X : x + w.X
          const ny = Number.isNaN(w.Y) ? y : absXYZ ? w.Y : y + w.Y
          const nz = Number.isNaN(w.Z) ? z : absXYZ ? w.Z : z + w.Z
          let de = 0
          if (!Number.isNaN(w.E)) {
            de = relE ? w.E : w.E - e
            e = relE ? e + w.E : w.E
          }
          const moved = nx !== x || ny !== y
          if (de > 0 && moved && g !== 0) {
            if (
              !commentLayers &&
              (!layer || Math.abs(nz - (layer.z ?? -1)) > 0.005) &&
              nz > (layer?.z ?? -1)
            )
              newLayer(nz)
            if (layer) {
              if (g === 1) addPoint(nx, ny)
              else {
                // arc: centre = start + (I, J); G2 clockwise, G3 counter-clockwise
                const cx = x + (Number.isNaN(w.I) ? 0 : w.I)
                const cy = y + (Number.isNaN(w.J) ? 0 : w.J)
                const r = Math.hypot(x - cx, y - cy)
                let a0 = Math.atan2(y - cy, x - cx)
                let a1 = Math.atan2(ny - cy, nx - cx)
                if (g === 2) {
                  if (a1 >= a0) a1 -= Math.PI * 2
                } else if (a1 <= a0) a1 += Math.PI * 2
                const sweep = a1 - a0
                // pieces: ~0.25 mm chords, at least 2, at most 64
                const pieces = Math.max(2, Math.min(64, Math.ceil((Math.abs(sweep) * r) / 0.25)))
                for (let k = 1; k < pieces; k++) {
                  const a = a0 + (sweep * k) / pieces
                  addPoint(cx + Math.cos(a) * r, cy + Math.sin(a) * r)
                }
                addPoint(nx, ny)
              }
            }
          } else if (moved) path = null // travel breaks the path
          x = nx
          y = ny
          z = nz
        }
      }
    }
    start = end + 1
  }
  // Layers without extrusion (or without a height) are dropped; heights default
  // to the step from the layer below.
  let prevZ = 0
  const out = []
  for (const l of layers) {
    if (l.z == null || Number.isNaN(l.z)) l.z = prevZ + (l.h || 0.2)
    if (!l.h || Number.isNaN(l.h)) l.h = Math.max(0.05, l.z - prevZ) || 0.2
    prevZ = l.z
    l.paths = l.paths.filter((p) => p.pts.length >= 4)
    if (commentLayers || l.paths.length) out.push(l)
  }
  // trailing empty layers (end G-code) are not real layers
  while (out.length && !out[out.length - 1].paths.length) out.pop()
  return out
}

// Ramer–Douglas–Peucker on a flat [x0, y0, x1, y1, …] array.
function simplify(pts, tol) {
  const n = pts.length / 2
  if (n <= 2 || tol <= 0) return pts
  const keep = new Uint8Array(n)
  keep[0] = keep[n - 1] = 1
  const stack = [0, n - 1]
  const t2 = tol * tol
  while (stack.length) {
    const b = stack.pop()
    const a = stack.pop()
    const ax = pts[a * 2],
      ay = pts[a * 2 + 1],
      bx = pts[b * 2],
      by = pts[b * 2 + 1]
    const dx = bx - ax,
      dy = by - ay
    const L2 = dx * dx + dy * dy
    let best = -1,
      bestD = t2
    for (let i = a + 1; i < b; i++) {
      const px = pts[i * 2] - ax,
        py = pts[i * 2 + 1] - ay
      let d
      if (L2 === 0) d = px * px + py * py
      else {
        const cr = px * dy - py * dx
        d = (cr * cr) / L2
      }
      if (d > bestD) {
        bestD = d
        best = i
      }
    }
    if (best > 0) {
      keep[best] = 1
      stack.push(a, best, best, b)
    }
  }
  const out = []
  for (let i = 0; i < n; i++) if (keep[i]) out.push(pts[i * 2], pts[i * 2 + 1])
  return out
}

const countSegs = (layers) =>
  layers.reduce((s, l) => s + l.paths.reduce((t, p) => t + p.pts.length / 2 - 1, 0), 0)

// Builds the binary + meta from extracted paths, simplifying to the budget.
export function encodePreview(rawLayers, { budget = DEFAULT_BUDGET } = {}) {
  const original = countSegs(rawLayers)
  let layers = rawLayers
  let tol = 0
  for (const t of [0.01, 0.03, 0.06, 0.12, 0.25, 0.5]) {
    if (countSegs(layers) <= budget) break
    tol = t
    layers = rawLayers.map((l) => ({
      ...l,
      paths: l.paths.map((p) => ({ tool: p.tool, pts: simplify(p.pts, t) })),
    }))
  }
  let minLen = 0
  let total = countSegs(layers)
  while (total > budget && minLen < 20) {
    minLen = minLen ? minLen * 2 : 0.5
    total = 0
    for (const l of layers)
      for (const p of l.paths) {
        let c = 0
        for (let i = 2; i < p.pts.length; i += 2)
          if (Math.hypot(p.pts[i] - p.pts[i - 2], p.pts[i + 1] - p.pts[i - 1]) >= minLen) c++
        total += c
      }
  }

  // bounding box of everything that is printed
  let minX = Infinity,
    minY = Infinity,
    maxX = -Infinity,
    maxY = -Infinity
  for (const l of layers)
    for (const p of l.paths)
      for (let i = 0; i < p.pts.length; i += 2) {
        const px = p.pts[i],
          py = p.pts[i + 1]
        if (px < minX) minX = px
        if (px > maxX) maxX = px
        if (py < minY) minY = py
        if (py > maxY) maxY = py
      }
  if (!Number.isFinite(minX)) throw new Error('the print file has no extrusion moves')
  const cx = (minX + maxX) / 2,
    cy = (minY + maxY) / 2
  const q = (v) => Math.max(-32767, Math.min(32767, Math.round(v * SCALE)))

  const segs = new Int16Array(total * 6)
  const meta = []
  const tools = new Set()
  let k = 0
  layers.forEach((l, li) => {
    const startK = k
    let len = 0
    for (const p of l.paths) {
      tools.add(p.tool)
      const pts = p.pts
      for (let i = 2; i < pts.length; i += 2) {
        const sl = Math.hypot(pts[i] - pts[i - 2], pts[i + 1] - pts[i - 1])
        if (sl < minLen) continue
        len += sl
        const o = k * 6
        segs[o] = q(pts[i - 2] - cx)
        segs[o + 1] = q(pts[i - 1] - cy)
        segs[o + 2] = q(pts[i] - cx)
        segs[o + 3] = q(pts[i + 1] - cy)
        segs[o + 4] = li + 1
        segs[o + 5] = (p.tool << 8) | 0
        k++
      }
    }
    // how far through the layer each segment is (by extruded length)
    let acc = 0
    for (let s = startK; s < k; s++) {
      const o = s * 6
      segs[o + 5] = (segs[o + 5] & 0xff00) | Math.min(255, Math.floor((acc / (len || 1)) * 256))
      acc += Math.hypot(segs[o + 2] - segs[o], segs[o + 3] - segs[o + 1]) / SCALE
    }
    meta.push({
      z: +l.z.toFixed(3),
      h: +l.h.toFixed(3),
      start: startK,
      count: k - startK,
      len: +len.toFixed(1),
    })
  })

  const maxZ = layers.length ? layers[layers.length - 1].z : 0
  return {
    meta: {
      format: 1,
      scale: SCALE,
      segments: k,
      originalSegments: original,
      simplified: tol > 0 || minLen > 0,
      layers: meta,
      tools: [...tools].sort((a, b) => a - b),
      bbox: {
        w: +(maxX - minX).toFixed(2),
        d: +(maxY - minY).toFixed(2),
        h: +maxZ.toFixed(2),
        cx: +cx.toFixed(2),
        cy: +cy.toFixed(2),
      },
    },
    bin: segs.buffer.slice(segs.byteOffset, segs.byteOffset + k * 12),
  }
}

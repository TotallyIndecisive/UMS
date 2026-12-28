// The print itself, drawn from its G-code (see server/gcode-preview.js): every
// extrusion is a small box between its two end points, drawn with GPU
// instancing so even a few hundred thousand of them stay smooth. One uniform,
// uProgress (layer number + fraction of the layer), decides what is already
// printed: printed beads are solid in the filament colour, with the newest ones
// glowing green; the rest is a faint ghost of the finished part. The model sits
// on a round base sized to its footprint.
import * as THREE from 'three'

const HEAD = /* glsl */ `
  attribute vec4 aSeg;   // x0, z0, x1, z1 (three.js units = mm, centred)
  attribute vec4 aLay;   // layer, fraction through the layer, top of layer (mm), layer height
  attribute vec3 aCol;
  uniform float uProgress;
  uniform float uWidth;
  uniform float uGhost;
  varying vec3 vCol;
  varying float vRecent;
  varying float vEdge;
  void segFrame(out vec3 p0, out vec3 dir, out vec3 side, out float len) {
    float y = aLay.z - aLay.w * 0.5;
    p0 = vec3(aSeg.x, y, aSeg.y);
    vec3 dv = vec3(aSeg.z, y, aSeg.w) - p0;
    len = length(dv);
    dir = len > 1e-5 ? dv / len : vec3(1.0, 0.0, 0.0);
    side = vec3(-dir.z, 0.0, dir.x);
  }
`
const BEGIN = /* glsl */ `
  vec3 bp0, bdir, bside; float blen;
  segFrame(bp0, bdir, bside, blen);
  float order = aLay.x + aLay.y;
  bool printed = order < uProgress;
  vec3 transformed = bp0 + bdir * (position.x * (blen + uWidth) - uWidth * 0.5)
    + vec3(0.0, 1.0, 0.0) * (position.y * aLay.w) + bside * (position.z * uWidth);
  if (printed == (uGhost > 0.5)) transformed = vec3(0.0); // not drawn in this pass: collapse it
  vCol = aCol;
  vEdge = position.y * 2.0; // -1 bottom … 1 top of the bead: shades the layer lines
  vRecent = printed ? pow(clamp(1.0 - (uProgress - order) / 1.2, 0.0, 1.0), 2.0) : 0.0;
`
const NORMAL = /* glsl */ `
  vec3 np0, ndir, nside; float nlen;
  segFrame(np0, ndir, nside, nlen);
  vec3 objectNormal = ndir * normal.x + vec3(0.0, 1.0, 0.0) * normal.y + nside * normal.z;
`

function patch(material, uniforms, { ghost }) {
  material.onBeforeCompile = (sh) => {
    Object.assign(sh.uniforms, uniforms, { uGhost: { value: ghost ? 1 : 0 } })
    sh.vertexShader = HEAD + sh.vertexShader.replace('#include <begin_vertex>', BEGIN)
    if (!ghost) {
      sh.vertexShader = sh.vertexShader.replace('#include <beginnormal_vertex>', NORMAL)
      sh.fragmentShader =
        'uniform vec3 uGlowColor;\nvarying vec3 vCol;\nvarying float vRecent;\nvarying float vEdge;\n' +
        sh.fragmentShader
          .replace(
            '#include <color_fragment>',
            '#include <color_fragment>\n diffuseColor.rgb = vCol * (0.72 + 0.28 * (1.0 - vEdge * vEdge));',
          )
          .replace(
            '#include <emissivemap_fragment>',
            '#include <emissivemap_fragment>\n totalEmissiveRadiance += uGlowColor * vRecent;',
          )
    }
  }
  material.customProgramCacheKey = () => (ghost ? 'print-ghost' : 'print-solid')
  return material
}

// Round base with a softened top edge and a thin green band.
function makeBase(radius) {
  const t = THREE.MathUtils.clamp(radius * 0.09, 1.4, 7)
  const e = t * 0.45
  const prof = [new THREE.Vector2(0, 0)]
  for (let i = 0; i <= 8; i++) {
    const a = (i / 8) * (Math.PI / 2)
    prof.push(new THREE.Vector2(radius - e + Math.sin(a) * e, -e + Math.cos(a) * e))
  }
  prof.push(new THREE.Vector2(radius, -t), new THREE.Vector2(0, -t))
  const base = new THREE.Group()
  const body = new THREE.Mesh(
    new THREE.LatheGeometry(prof, 128),
    new THREE.MeshStandardMaterial({ color: 0x2c2f33, roughness: 0.42, metalness: 0.25 }),
  )
  body.receiveShadow = true
  base.add(body)
  const band = new THREE.Mesh(
    new THREE.CylinderGeometry(radius * 1.002, radius * 1.002, t * 0.16, 128, 1, true),
    new THREE.MeshStandardMaterial({
      color: 0x00ae42,
      emissive: 0x00ae42,
      emissiveIntensity: 0.35,
      roughness: 0.4,
    }),
  )
  band.position.y = -t * 0.62
  base.add(band)
  return { base, thickness: t }
}

export function disposeTree(obj) {
  obj.traverse((o) => {
    o.geometry?.dispose()
    if (o.material) [].concat(o.material).forEach((m) => m.dispose())
  })
}

export function createPrintModel() {
  const group = new THREE.Group()
  const uniforms = {
    uProgress: { value: 0 },
    uWidth: { value: 0.48 },
    uGlowColor: { value: new THREE.Color(0x19d061).multiplyScalar(1.4) },
  }
  let parts = null // { solid, ghost, base, meta }

  function clear() {
    if (!parts) return
    group.remove(parts.solid, parts.ghost, parts.base)
    parts.solid.geometry.dispose() // the ghost shares the instance buffers, not the geometry
    parts.ghost.geometry.dispose()
    parts.solid.material.dispose()
    parts.ghost.material.dispose()
    disposeTree(parts.base)
    parts = null
  }

  // meta: from /api/preview/:id; buf: ArrayBuffer of Int16 × 6 per segment.
  function build(meta, buf) {
    clear()
    const n = meta.segments
    const seg = new Int16Array(buf, 0, n * 6)
    const useg = new Uint16Array(buf, 0, n * 6)
    const s = 1 / meta.scale
    const aSeg = new Float32Array(n * 4)
    const aLay = new Float32Array(n * 4)
    const aCol = new Float32Array(n * 3)
    const palette = {}
    for (const [t, hex] of Object.entries(meta.colors || {})) palette[t] = new THREE.Color(hex)
    const fallback = new THREE.Color(0xf2f2ec)
    for (let i = 0; i < n; i++) {
      const o = i * 6
      aSeg[i * 4] = seg[o] * s
      aSeg[i * 4 + 1] = -seg[o + 1] * s // printer Y (back) → three.js -Z
      aSeg[i * 4 + 2] = seg[o + 2] * s
      aSeg[i * 4 + 3] = -seg[o + 3] * s
      const layer = useg[o + 4]
      const L = meta.layers[layer - 1] || { z: 0, h: 0.2 }
      aLay[i * 4] = layer
      aLay[i * 4 + 1] = (useg[o + 5] & 255) / 256
      aLay[i * 4 + 2] = L.z
      aLay[i * 4 + 3] = L.h
      const c = palette[useg[o + 5] >> 8] || fallback
      aCol[i * 3] = c.r
      aCol[i * 3 + 1] = c.g
      aCol[i * 3 + 2] = c.b
    }
    const attrs = {
      aSeg: new THREE.InstancedBufferAttribute(aSeg, 4),
      aLay: new THREE.InstancedBufferAttribute(aLay, 4),
      aCol: new THREE.InstancedBufferAttribute(aCol, 3),
    }
    const instanced = (src) => {
      const g = new THREE.InstancedBufferGeometry()
      g.index = src.index
      g.setAttribute('position', src.getAttribute('position'))
      g.setAttribute('normal', src.getAttribute('normal'))
      for (const [k, a] of Object.entries(attrs)) g.setAttribute(k, a)
      g.instanceCount = n
      return g
    }
    const box = new THREE.BoxGeometry(1, 1, 1).translate(0.5, 0, 0)
    const quad = new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2).translate(0.5, 0, 0)
    const solid = new THREE.Mesh(
      instanced(box),
      patch(new THREE.MeshStandardMaterial({ roughness: 0.62, metalness: 0.0 }), uniforms, {
        ghost: false,
      }),
    )
    const ghost = new THREE.Mesh(
      instanced(quad),
      patch(
        new THREE.MeshBasicMaterial({
          color: 0xffffff,
          transparent: true,
          opacity: 0.06,
          depthWrite: false,
        }),
        uniforms,
        { ghost: true },
      ),
    )
    box.dispose()
    quad.dispose()
    solid.frustumCulled = ghost.frustumCulled = false // positions come from the shader
    ghost.renderOrder = 1

    const { w, d, h } = meta.bbox
    const radius = 0.5 * Math.hypot(w, d) + Math.max(3, 0.08 * Math.max(w, d))
    const { base } = makeBase(radius)
    group.add(base, solid, ghost)
    parts = { solid, ghost, base, meta }
    return { radius, height: h, layers: meta.layers.length }
  }

  return {
    group,
    build,
    clear,
    get meta() {
      return parts?.meta || null
    },
    setProgress(p) {
      uniforms.uProgress.value = p
    },
    // the newest layers glow green only while printing
    setGlow(on) {
      uniforms.uGlowColor.value.setHex(0x19d061).multiplyScalar(on ? 1.4 : 0)
    },
  }
}

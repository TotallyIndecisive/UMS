import * as THREE from 'three'
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js'
import { createPrintModel } from './print-model.js'

export function scene(canvas, meta, bin) {
  const model = createPrintModel()
  const { radius, height } = model.build(meta, bin)
  const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true })
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2))
  const world = new THREE.Scene()
  const sun = new THREE.DirectionalLight(0xffffff, 2.5)
  sun.position.set(3, 6, 5)
  world.add(model.group, new THREE.HemisphereLight(0xffffff, 0x8e80af, 1.65), sun)
  const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 10000)
  const controls = new OrbitControls(camera, canvas)
  controls.target.set(0, height / 2, 0)
  controls.enablePan = false
  const size = Math.hypot(radius, height / 2)
  controls.minDistance = size * 0.4
  controls.maxDistance = size * 12
  const draw = () => renderer.render(world, camera)
  controls.addEventListener('change', draw)
  function resize() {
    const { clientWidth: w, clientHeight: h } = canvas
    if (!w || !h) return
    renderer.setSize(w, h, false)
    camera.aspect = w / h
    camera.updateProjectionMatrix()
    camera.position
      .set(0.85, 0.76, 1.35)
      .setLength((size * 3.15) / Math.min(1, camera.aspect))
      .add(controls.target)
    controls.update()
    draw()
  }
  const watcher = new ResizeObserver(resize)
  watcher.observe(canvas)
  resize()
  return {
    update(layer, live) {
      model.setGlow(live)
      model.setProgress(layer + 1)
      draw()
    },
    destroy() {
      watcher.disconnect()
      controls.dispose()
      model.clear()
      renderer.dispose()
    },
  }
}

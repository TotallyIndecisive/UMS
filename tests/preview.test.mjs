import { test } from 'node:test'
import assert from 'node:assert/strict'
import { zipSync, strToU8 } from 'fflate'
import { mockGcode } from '../src/components/device/model/mock-gcode.js'
test('Sliced archive uses the requested plate, extrusion paths and colour', async () => {
  let result
  globalThis.self = {
    postMessage: (data) => {
      result = data
    },
  }
  try {
    await import('../src/components/device/model/preview-worker.js')
    const buffer = zipSync({
      'Metadata/plate_1.gcode': mockGcode({ layers: 10 }),
      'Metadata/plate_2.gcode': mockGcode({ layers: 30 }),
      'Metadata/slice_info.config': strToU8(
        '<plate><metadata key="index" value="2"/><filament id="1" type="PLA" color="#334455"/></plate>',
      ),
    }).buffer
    self.onmessage({ data: { kind: '3mf', plate: 2, buffer } })
    assert.equal(result.meta.layers.length, 30)
    assert.equal(result.meta.colors[0], '#334455')
    assert.ok(result.meta.segments > 0)
    assert.equal(result.bin.byteLength, result.meta.segments * 12)
    self.onmessage({
      data: { kind: '3mf', buffer: zipSync({ '3D/3dmodel.model': strToU8('model') }).buffer },
    })
    assert.match(result.error, /no sliced G-code/)
  } finally {
    delete globalThis.self
  }
})

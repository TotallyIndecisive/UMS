import { unzipSync, strFromU8 } from 'fflate'
import { extractPaths, encodePreview } from './gcode-preview.js'
import { parseSliceInfo } from './threemf.js'
import { mockGcode, MOCK_COLORS } from './mock-gcode.js'

function run({ kind, buffer, plate, budget }) {
  let gcode
  let filaments = []
  if (kind === 'mock' || kind === 'mock-organiser') {
    gcode = mockGcode({ organiser: kind === 'mock-organiser' })
    filaments = MOCK_COLORS.map((color, i) => ({ id: i + 1, type: 'PLA', color }))
  } else if (kind === 'gcode') {
    gcode = new Uint8Array(buffer)
  } else {
    let files
    let total = 0
    try {
      files = unzipSync(new Uint8Array(buffer), {
        filter: (f) => {
          if (!/^Metadata\/(plate_\d+\.gcode|slice_info\.config)$/i.test(f.name)) return false
          total += f.originalSize
          if (total > 192 * 1024 * 1024) throw Error('file too large')
          return true
        },
      })
    } catch {
      throw new Error('the print file is not a readable .3mf')
    }
    const names = Object.keys(files).filter((k) => /plate_\d+\.gcode$/i.test(k))
    const want = names.find((k) => new RegExp(`plate_${plate}\\.gcode$`, 'i').test(k)) || names[0]
    if (!want) throw new Error('the print file has no sliced G-code in it')
    gcode = files[want]
    const plateNo = Number(/plate_(\d+)/i.exec(want)[1])
    const info = Object.keys(files).find((k) => /slice_info\.config$/i.test(k))
    if (info) {
      const plates = parseSliceInfo(strFromU8(files[info]))
      filaments = (plates.find((p) => p.index === plateNo) || plates[0])?.filaments || []
    }
  }
  const { meta, bin } = encodePreview(extractPaths(gcode), { budget })
  meta.filaments = filaments.map((f) => ({ id: f.id, type: f.type, color: f.color }))
  meta.colors = Object.fromEntries(
    filaments.filter((f) => /^#[0-9a-f]{6}$/i.test(f.color)).map((f) => [f.id - 1, f.color]),
  )
  return { meta, bin }
}

self.onmessage = ({ data }) => {
  try {
    const { meta, bin } = run(data)
    self.postMessage({ meta, bin }, [bin])
  } catch (e) {
    self.postMessage({ error: e.message })
  }
}

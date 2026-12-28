import type { Fleet, Printer } from './devices'
const base = { connection: 'Online', state: 'IDLE', wifi: '−52 dBm', bed: 27 }
let devices: Printer[] = [
  {
    serial: 'MINI01',
    name: 'A1 mini',
    model: 'A1 mini',
    mode: 'LAN',
    ip: '192.168.1.5',
    feeds: {},
    status: { ...base, nozzle: 29 },
  },
  {
    serial: 'DEMOX2D',
    name: 'X2D Combo',
    model: 'X2D',
    mode: 'Cloud',
    ip: '',
    feeds: {},
    status: {
      ...base,
      units: 1,
      models: { 0: 'AMS 2 Pro' },
      left: { temp: 34 },
      right: { temp: 36 },
      trays: { a0: { material: 'PLA', color: '222222' } },
    },
  },
]
export function fixture(op: string, arg: Record<string, unknown>): Fleet {
  const selected = devices.find((d) => d.serial === arg.serial)
  if (op === 'add' || op === 'remove') devices = devices.filter((d) => d !== selected)
  if (op === 'add')
    devices.push({
      serial: String(arg.serial),
      name: String(arg.name),
      mode: String(arg.mode),
      model: String(arg.model),
      ip: String(arg.ip),
      cameras: selected?.cameras,
      feeds: selected?.feeds || {},
      status: { ...base, nozzle: 24 },
    })
  if (selected && (op === 'camera' || op === 'forget')) {
    const list = (selected.cameras ??= [])
    const index = list.findIndex((c) => c.id === arg.id)
    if (op === 'forget') {
      if (index >= 0) list.splice(index, 1)
    } else {
      const names = devices
        .flatMap((d) => d.cameras ?? [])
        .filter((c) => c.id !== arg.id)
        .map((c) => c.name.toLowerCase())
      let name = String(arg.name).trim() || 'cam'
      const stem = name.replace(/\[\d+\]$/, '')
      let n = 2
      while (names.includes(name.toLowerCase())) name = stem + '[' + n++ + ']'
      list[index < 0 ? list.length : index] = {
        name,
        id: String(arg.id || crypto.randomUUID()),
        model: String(arg.model),
        ip: String(arg.ip),
        user: String(arg.user),
        standard: Boolean(arg.standard),
      }
    }
  }
  if (op === 'logout' && selected) selected.status = { connection: 'Signed out' }
  if (op === 'link' && selected) selected.feeds[String(arg.slot)] = String(arg.spool)
  return { devices: structuredClone(devices), history: [], revision: -1 }
}

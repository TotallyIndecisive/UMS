import { read } from './mock'
import { slots, supportsWrite, type Fleet, type Printer } from './devices'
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
      trays: {
        a0: { material: 'PLA', color: '222222' },
        a1: { empty: true },
        a2: { material: 'PLA', color: 'ffffff' },
        a3: { material: 'PETG', rfid: true, color: 'ffaa00' },
      },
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
  if (op === 'move' && selected) {
    const key = String(arg.slot),
      action = String(arg.action)
    const available = selected.controls?.[key]
    if (
      !available ||
      selected.mode !== 'LAN' ||
      selected.status.state !== 'IDLE' ||
      selected.motion?.state === 'pending' ||
      (action === 'load'
        ? !available.load.includes(String(arg.head))
        : available.unload !== arg.head)
    )
      throw Error('Printer is unavailable.')
    const id = crypto.randomUUID()
    selected.motion = {
      id,
      slot: key,
      action,
      state: 'pending',
      message: 'Follow the printer screen. Waiting for the filament sensor…',
    }
    setTimeout(() => {
      if (action === 'load') selected.feeds[key] = String(arg.spool)
      else delete selected.feeds[key]
      if (selected.sync) delete selected.sync[key]
      selected.motion = {
        id,
        completed: Date.now(),
        slot: key,
        action,
        state: 'done',
        message:
          action === 'load'
            ? 'Filament detected. Spool linked.'
            : 'Filament unloaded. Feed unlinked.',
      }
    }, 650)
  }
  if (op === 'link' && selected) {
    const slot = String(arg.slot)
    selected.feeds[slot] = String(arg.spool)
    const sync = (selected.sync ??= {})
    delete sync[slot]
    const spool = read().spools.find((x) => x.id === arg.spool)
    if (arg.sync && spool && supportsWrite(selected, slot)) {
      if (selected.status.trays?.[slot]?.empty)
        sync[slot] = {
          state: 'unconfirmed',
          message: 'Saved in UMS. This AMS slot is empty. Load the spool, then retry.',
        }
      else if (selected.status.connection !== 'Online' || selected.status.state !== 'IDLE')
        sync[slot] = { state: 'unconfirmed', message: 'Saved in UMS. Reconnect an idle printer.' }
      else {
        const trays = (selected.status.trays ??= {})
        trays[slot] = { material: spool.material.split(' ')[0], color: spool.color.slice(1) }
        sync[slot] = {
          state: 'confirmed',
          message: 'Simulated printer confirmed the filament settings.',
        }
      }
    }
  }
  for (const d of devices) {
    if (d.mode !== 'LAN') continue
    const controls: NonNullable<Printer['controls']> = {}
    for (const { id } of slots(d)) {
      const heads = d.model === 'X2D' ? ['right', 'left'] : ['nozzle']
      controls[id] =
        d.status.state !== 'IDLE' || d.status.connection !== 'Online' || d.status.trays?.[id]?.empty
          ? { load: [], reason: 'Printer or tray unavailable.' }
          : d.feeds[id]
            ? { load: [], unload: heads[0] }
            : { load: heads }
    }
    d.controls = controls
  }
  return { devices: structuredClone(devices), history: [], revision: -1 }
}

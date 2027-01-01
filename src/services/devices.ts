import { invoke } from '@tauri-apps/api/core'
import { mock } from './storage'
type Head = { temp?: number; target?: number; slot?: string }
export type Camera = {
  id: string
  name: string
  ip: string
  user: string
  model: string
  standard: boolean
}
export type Printer = {
  cameras?: Camera[]
  name: string
  serial: string
  model: string
  mode: string
  china?: boolean
  ip: string
  controls?: Record<string, { load: string[]; empty?: boolean; unload?: string; reason?: string }>
  motion?: {
    id: string
    completed?: number
    action: string
    slot: string
    state: 'pending' | 'done' | 'error'
    message: string
  }
  feeds: Record<string, string>
  sync?: Record<string, { state: 'pending' | 'confirmed' | 'unconfirmed'; message: string }>
  status: {
    plate?: string
    start?: string
    state?: string
    seen?: number
    connection: string
    percent?: number
    minutes?: number
    title?: string
    file?: string
    layer?: number
    layers?: number
    bed?: number
    bedTarget?: number
    nozzle?: number
    target?: number
    wifi?: string
    left?: Head
    right?: Head
    units?: number
    models?: Record<number, string>
    trays?: Record<
      string,
      { material?: string; color?: string; empty?: boolean; rfid?: boolean; reading?: boolean }
    >
    warning?: string
  }
}
export type Print = {
  id: string
  printer: string
  title: string
  ended: number
  status: string
  receipt?: { name: string; used: number; requested: number }[]
}
export type Fleet = { devices: Printer[]; history: Print[]; revision: number }
export type AccountPrinter = { name: string; model: string; serial: string; online: boolean }
export function discover(token: string, china: boolean) {
  if (mock)
    return Promise.resolve([{ name: 'Studio', serial: 'DEMOX2D', model: 'X2D', online: true }])
  return invoke<AccountPrinter[]>('printers', { op: 'discover', arg: { token, china } })
}
export async function devices(op: string, arg: Record<string, unknown>): Promise<Fleet> {
  if (!mock) return invoke('printers', { op, arg })
  const { fixture } = await import('./printerMock')
  return fixture(op, arg)
}
export function slots(d: Printer) {
  const list = [{ id: 'ext', label: 'External spool' }]
  if (d.model === 'X2D') list.push({ id: 'ext2', label: 'External spool 2' })
  for (let u = 0; u < 4; u++) {
    if (!((d.status.units ?? 0) & (1 << u))) continue
    for (let i = 0; i < 4; i++)
      list.push({
        id: 'a' + (u * 4 + i),
        label: (d.status.models?.[u] ?? 'AMS') + ' · ' + String.fromCharCode(65 + u) + (i + 1),
      })
  }
  return list
}

export function supportsWrite(d: Printer, slot: string) {
  if (slot === 'ext') return true
  if (d.model !== 'X2D') return false
  if (slot === 'ext2') return true
  const unit = Math.floor(Number(slot.slice(1)) / 4)
  return (
    slot.startsWith('a') &&
    d.status.models?.[unit] === 'AMS 2 Pro' &&
    !!((d.status.units ?? 0) & (1 << unit))
  )
}

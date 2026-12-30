export const currencies = { GBP: '£', USD: '$', EUR: '€', CAD: 'CA$', AUD: 'A$', JPY: '¥' }
export type Preferences = { currency: keyof typeof currencies; dark: boolean; list: boolean }
export type Spool = {
  id: string
  name: string
  brand: string
  material: string
  color: string
  plate: string
  capacity: number
  remaining: number
  cost: number
  temps: number[]
  archived: boolean
}
export type Entry = { spool: string; delta: number; balance: number; recorded: number }
export type Library = {
  format: 1
  revision: number
  prefs: Preferences
  spools: Spool[]
  products?: Record<string, Spool>
  history: Entry[]
}
export type Change =
  | { type: 'batch'; value: { spools: Spool[]; products: Record<string, Spool> } }
  | { type: 'save'; value: Spool }
  | { type: 'delete'; value: string }
  | { type: 'settings'; value: Preferences }
  | { type: 'restore'; value: Library }
export const empty = (): Library => ({
  format: 1,
  revision: 0,
  prefs: { currency: 'GBP', dark: false, list: false },
  spools: [],
  history: [],
})
export const materials: Record<string, number[]> = {
  'PLA Basic': [190, 240, 45, 65],
  'PLA Matte': [190, 240, 45, 65],
  'PLA Silk': [210, 240, 45, 65],
  'PLA Glow': [190, 240, 45, 65],
  'PLA Marble': [190, 240, 45, 65],
  'PETG Basic': [240, 270, 60, 80],
  'PETG Matte': [240, 270, 60, 80],
  'ABS Basic': [240, 280, 90, 100],
  'TPU 90A': [200, 250, 35, 45],
  ASA: [240, 280, 90, 100],
  PC: [260, 290, 100, 120],
  PA: [260, 300, 100, 120],
}
export const brands = [
  'Bambu Lab',
  'Generic',
  'Anycubic',
  'Polymaker',
  'eSUN',
  'SUNLU',
  'Overture',
  'Prusament',
  'Elegoo',
  'Creality',
]
export const colours = [
  '#d8ef13',
  '#23aaf7',
  '#ff6420',
  '#b89aff',
  '#ed3540',
  '#02996b',
  '#424246',
  '#f4f2f0',
]
export function newSpool(): Spool {
  return {
    id: crypto.randomUUID(),
    name: '',
    brand: 'Bambu Lab',
    material: 'PLA Basic',
    color: colours[0],
    capacity: 1000000,
    remaining: 1000000,
    cost: 0,
    temps: [...materials['PLA Basic']],
    plate: 'Textured PEI',
    archived: false,
  }
}
export const kind = (s: Spool) => s.material.trim().split(/[ -]/)[0].toUpperCase()
export const ratio = (s: Spool) => s.remaining / s.capacity
export const low = (s: Spool) => s.remaining * 5 <= s.capacity
export const grams = (mg: number) => mg / 1000 + ' g'
export const kg = (mg: number) => (mg / 1000000).toFixed(2)
// Preserve the entered amount when switching the display currency, including JPY.
export const costScale = 100
export const money = (cost: number, p: Preferences) =>
  new Intl.NumberFormat('en-GB', { style: 'currency', currency: p.currency }).format(
    cost / costScale,
  )
export function uniqueName(spools: Spool[], raw: string, id: string) {
  const names = new Set(spools.filter((x) => x.id !== id).map((x) => x.name.toLowerCase()))
  let result = raw.trim(),
    n = 2
  const base = result.replace(/ \(\d+\)$/, '')
  while (names.has(result.toLowerCase())) result = base + ' (' + n++ + ')'
  return result
}
export function stats(spools: Spool[]) {
  return {
    count: spools.length,
    remaining: spools.reduce((sum, x) => sum + x.remaining, 0),
    cost: spools.reduce((sum, x) => sum + x.cost * ratio(x), 0),
    critical: spools.filter(low).length,
  }
}
export function grouped(spools: Spool[], category: string, query: string) {
  const groups = new Map<string, Spool[]>()
  for (const s of spools) {
    const key = kind(s)
    if (category === 'Critically low' ? !low(s) : category !== 'All' && category !== key) continue
    if (![s.name, s.brand, s.material].join(' ').toLowerCase().includes(query.trim().toLowerCase()))
      continue
    if (!groups.has(key)) groups.set(key, [])
    groups.get(key)!.push(s)
  }
  return [...groups].sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
}
function rank(s: string) {
  const i = ['PLA', 'PETG', 'ABS', 'TPU', 'ASA', 'PC', 'PA'].indexOf(s)
  return i < 0 ? 99 : i
}
export function opening(s: Spool): Entry {
  return { spool: s.id, delta: s.remaining, balance: s.remaining, recorded: Date.now() }
}
// Only copy supported inventory fields from the previous app, never connection data.
export function readBackup(text: string, prefs: Preferences): Library {
  const file = JSON.parse(text)
  if (file?.format === 1 && Array.isArray(file.spools) && Array.isArray(file.history) && file.prefs)
    return file
  if (!Array.isArray(file?.filaments) || !file.filaments.length)
    throw Error('Choose a UMS backup or a legacy db.json containing filaments.')
  const result = empty()
  result.prefs = { ...prefs }
  for (const item of file.filaments) {
    const s = newSpool()
    if (
      typeof item.name !== 'string' ||
      !item.name.trim() ||
      !Number.isFinite(item.weightBoughtKg) ||
      !Number.isFinite(item.remainingG)
    )
      throw Error('Missing name, capacity or weight in the old library.')
    s.id = String(item.id || s.id)
    s.name = uniqueName(result.spools, item.name, s.id)
    s.brand = String(item.brand || 'Generic')
    s.material = String(item.material || item.type || 'PLA Basic').trim()
    s.capacity = Math.round(item.weightBoughtKg * 1000000)
    s.remaining = Math.round(item.remainingG * 1000)
    s.cost = Math.round((item.cost ?? 0) * costScale)
    if (item.color) s.color = item.color
    const defaults = Object.hasOwn(materials, s.material) ? materials[s.material] : s.temps
    s.temps = [item.nozzleTempMin, item.nozzleTempMax, item.bedPeiMin, item.bedPeiMax].map(
      (v, i) => v ?? defaults[i],
    )
    result.spools.push(s)
    result.history.push(opening(s))
  }
  return result
}

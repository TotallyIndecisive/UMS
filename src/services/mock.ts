import {
  newSpool,
  empty,
  opening,
  colours,
  materials,
  type Library,
  type Change,
} from './inventory'
const key = 'ums-v1-mock'
export function read(): Library {
  const saved = localStorage.getItem(key)
  if (saved) return JSON.parse(saved)
  const lib = empty()
  const names = [
    'Signal Lime',
    'Tropical Blue',
    'Mandarin Orange',
    'Soft Lilac',
    'Flame Red',
    'Forest Green',
    'Carbon Black',
    'Jade White',
  ]
  lib.spools = names.map((name, i) => {
    const material = [
      'PLA Basic',
      'PLA Basic',
      'PETG Basic',
      'PLA Basic',
      'TPU 90A',
      'PETG Basic',
      'ABS Basic',
      'PLA Basic',
    ][i]
    return {
      ...newSpool(),
      name,
      material,
      temps: materials[material],
      brand: [
        'Bambu Lab',
        'Anycubic',
        'Bambu Lab',
        'Polymaker',
        'eSUN',
        'Bambu Lab',
        'Anycubic',
        'Bambu Lab',
      ][i],
      remaining: [824, 660, 345, 920, 98, 517, 128, 745][i] * 1000,
      cost: [1999, 1599, 2199, 2200, 2450, 1850, 1700, 1999][i],
      color: colours[i],
    }
  })
  lib.history = lib.spools.map(opening)
  localStorage.setItem(key, JSON.stringify(lib))
  return lib
}
export function save(lib: Library, change: Change) {
  const state: Library = JSON.parse(JSON.stringify(lib))
  if (change.type === 'batch') {
    state.spools.unshift(...change.value.spools)
    state.history.push(...change.value.spools.map(opening))
    state.products = { ...state.products, ...change.value.products }
  }
  if (change.type === 'restore') Object.assign(state, change.value)
  if (change.type === 'settings') state.prefs = change.value
  if (change.type === 'delete') {
    state.spools = state.spools.filter((x) => x.id !== change.value)
    state.history = state.history.filter((h) => h.spool !== change.value)
  }
  if (change.type === 'save') {
    const s = change.value,
      i = state.spools.findIndex((x) => x.id === s.id)
    const old = state.spools[i]?.remaining
    if (old !== s.remaining) state.history.push({ ...opening(s), delta: s.remaining - (old ?? 0) })
    if (i < 0) state.spools.unshift(s)
    else state.spools[i] = s
  }
  state.revision++
  localStorage.setItem(key, JSON.stringify(state))
  return state
}

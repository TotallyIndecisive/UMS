import { materials, newSpool, uniqueName, type Library, type Spool } from './inventory'
import catalogue from '../assets/catalogue.json'
export type Line = {
  spool: Spool
  code: string
  qty: number
  grams: number
  left: number
  price: number
  source: string
  remember: boolean
}
export function line(lib: Library, code = ''): Line {
  const codes: Record<string, string> = catalogue.codes
  const colours: Record<string, string[]> = catalogue.colours
  const key = Object.hasOwn(codes, code) ? codes[code] : code
  const product = Object.hasOwn(colours, key) ? colours[key] : null
  const saved = lib.products && Object.hasOwn(lib.products, code) ? lib.products[code] : null
  const spool = newSpool()
  let source = code ? 'Unknown code · enter details' : 'Manual entry'
  if (saved) {
    Object.assign(spool, saved, { id: spool.id, archived: false })
    source = 'My catalogue'
  } else if (product) {
    const [material, name, color] = product
    Object.assign(spool, {
      material,
      name,
      color,
      temps: Object.hasOwn(materials, material) ? materials[material] : [0, 0, 0, 0],
    })
    source = 'Bambu Lab · ' + key
  } else if (code) {
    spool.brand = 'Generic'
    spool.material = ''
  }
  return {
    spool,
    code,
    source,
    qty: 1,
    grams: spool.capacity / 1000,
    left: spool.capacity / 1000,
    price: spool.cost / 100,
    remember: !!code,
  }
}
export function expand(lib: Library, lines: Line[], total?: number) {
  const spools: Spool[] = []
  const products: Record<string, Spool> = Object.create(null)
  const count = lines.reduce((sum, l) => sum + l.qty, 0)
  if (!Number.isInteger(count) || count < 1 || count > 500) throw Error('Choose 1–500 spools.')
  const cost = Math.round((total ?? 0) * 100)
  for (const l of lines) {
    if (
      !Number.isInteger(l.qty) ||
      l.qty < 1 ||
      !l.spool.name.trim() ||
      !l.spool.material.trim() ||
      !l.spool.brand.trim() ||
      !(l.grams > 0 && l.left >= 0 && l.left <= l.grams) ||
      !(l.price >= 0)
    )
      throw Error('Check names, materials, quantities and weights.')
    for (let i = 0; i < l.qty; i++) {
      const id = crypto.randomUUID()
      const spool = {
        ...l.spool,
        id,
        name: uniqueName([...lib.spools, ...spools], l.spool.name, id),
        capacity: Math.round(l.grams * 1000),
        remaining: Math.round(l.left * 1000),
        cost:
          total === undefined
            ? Math.round(l.price * 100)
            : Math.floor(cost / count) + Number(spools.length < cost % count),
      }
      spools.push(spool)
      if (l.remember && l.code)
        products[l.code] = { ...spool, name: l.spool.name.trim(), remaining: spool.capacity }
    }
  }
  return { spools, products }
}

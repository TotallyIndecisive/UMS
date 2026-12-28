const attrs = (tag) => {
  const out = {}
  for (const m of tag.matchAll(/([\w:-]+)="([^"]*)"/g)) out[m[1]] = m[2]
  return out
}

export function parseSliceInfo(xml) {
  const plates = []
  for (const pm of xml.matchAll(/<plate>([\s\S]*?)<\/plate>/g)) {
    const body = pm[1]
    const meta = {}
    for (const mm of body.matchAll(/<metadata\s[^>]*\/>/g)) {
      const a = attrs(mm[0])
      if (a.key) meta[a.key] = a.value
    }
    const filaments = [...body.matchAll(/<filament\s[^>]*\/>/g)].map((fm) => {
      const a = attrs(fm[0])
      return {
        id: Number(a.id),
        type: a.type || '',
        color: (a.color || '').slice(0, 7),
        presetId: a.tray_info_idx || '',
        usedM: Number(a.used_m || 0),
        usedG: Number(a.used_g || 0),
      }
    })
    plates.push({
      index: Number(meta.index || plates.length + 1),
      predictionSec: Number(meta.prediction || 0),
      weightG: Number(meta.weight || filaments.reduce((s, f) => s + f.usedG, 0)),
      filaments,
    })
  }
  return plates
}

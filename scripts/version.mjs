import { readFileSync, writeFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { resolve } from 'node:path'

export function parseVersion(value) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(value))
    throw Error('Expected a stable major.minor.patch version')
  const [major, minor, patch] = value.split('.').map(Number)
  const androidCode = major * 1000000 + minor * 1000 + patch
  if (minor >= 1000 || patch >= 1000 || androidCode < 1 || androidCode > 2100000000)
    throw Error('Version outside the shared Android version code range')
  return { version: value, tag: 'v' + value, androidCode }
}

export function verify({ set, tag, root = '.' } = {}) {
  const read = (file) => readFileSync(resolve(root, file), 'utf8')
  const pkg = JSON.parse(read('package.json'))
  const info = parseVersion(set ?? pkg.version)
  if (tag !== undefined && tag !== info.tag) throw Error('Tag must match ' + info.tag)
  const updates = new Map()
  for (const file of ['package.json', 'package-lock.json', 'src-tauri/tauri.conf.json']) {
    const source = read(file)
    const data = JSON.parse(source)
    const current =
      file === 'package-lock.json' ? [data.version, data.packages[''].version] : [data.version]
    if (!set && current.some((v) => v !== info.version)) throw Error('Version mismatch in ' + file)
    data.version = info.version
    if (file === 'package-lock.json') data.packages[''].version = info.version
    const changed = current.every((v) => v === info.version)
      ? source
      : source.replace(
          /^( {2}| {6})"version": "([^"]+)"(,?)$/gm,
          (line, indent, version, comma, offset) => {
            if (
              indent.length === 6 &&
              (file !== 'package-lock.json' || offset > source.indexOf('    "node_modules/'))
            )
              return line
            return indent + '"version": "' + info.version + '"' + comma
          },
        )
    if (JSON.stringify(JSON.parse(changed)) !== JSON.stringify(data))
      throw Error('Unexpected version layout in ' + file)
    updates.set(file, changed)
  }
  for (const file of ['src-tauri/Cargo.toml', 'src-tauri/Cargo.lock']) {
    const source = read(file)
    const pattern = /^(name = "ums"\nversion = ")([^"]+)"/m
    const match = source.match(pattern)
    if (!match || (!set && match[2] !== info.version)) throw Error('Version mismatch in ' + file)
    updates.set(
      file,
      source.replace(pattern, (_, prefix) => prefix + info.version + '"'),
    )
  }
  if (set) for (const [file, contents] of updates) writeFileSync(resolve(root, file), contents)
  return info
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, value] = process.argv.slice(2)
  if (mode === 'set' && !value) throw Error('Use npm run version:set -- X.Y.Z')
  if (mode && mode !== 'set' && mode !== 'check') throw Error('Expected check or set')
  const info = verify(mode === 'set' ? { set: value } : { tag: value })
  console.log(info.tag + ' · Android version code ' + info.androidCode)
}

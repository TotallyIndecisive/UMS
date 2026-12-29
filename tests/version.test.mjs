import { test } from 'node:test'
import assert from 'node:assert/strict'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { parseVersion, verify } from '../scripts/version.mjs'

test('stable tags and future Android codes agree', () => {
  assert.equal(parseVersion('0.1.0').androidCode, 1000)
  assert.equal(parseVersion('1.2.3').androidCode, 1002003)
  for (const invalid of ['v0.1.0', '1.02.3', '0.1.0-beta', '1.1000.0', '1.0.1000', '0.0.0'])
    assert.throws(() => parseVersion(invalid))
  assert.throws(() => verify({ tag: 'v9.8.7-beta' }), /Tag must match/)
})

test('version sync and mismatched manifest detection in a disposable project', () => {
  const root = mkdtempSync(join(tmpdir(), 'ums-versions-'))
  try {
    mkdirSync(join(root, 'src-tauri'))
    const files = [
      'package.json',
      'package-lock.json',
      'src-tauri/tauri.conf.json',
      'src-tauri/Cargo.toml',
      'src-tauri/Cargo.lock',
    ]
    for (const file of files) copyFileSync(file, join(root, file))
    const original = verify({ root })
    verify({ root, set: '2.3.4' })
    assert.equal(verify({ root, tag: 'v2.3.4' }).androidCode, 2003004)
    verify({ root, set: original.version })
    for (const file of files) assert.deepEqual(readFileSync(file), readFileSync(join(root, file)))
    writeFileSync(join(root, 'src-tauri/tauri.conf.json'), '{"version":"anything"}')
    assert.throws(() => verify({ root }), /Version mismatch/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

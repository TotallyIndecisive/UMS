import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { verify } from './version.mjs'

const { version, tag } = verify()
const notes = readFileSync('docs/releases/' + tag + '.md', 'utf8')
for (const section of ['Shared', 'macOS', 'Android']) {
  if (!notes.includes('## ' + section + '\n')) throw Error('Missing release section ' + section)
}
const out = 'release/' + tag
const bundle = 'src-tauri/target/release/bundle'
const app = bundle + '/macos/Update My Spool.app'
const base = 'UMS-' + tag + '-macos-arm64'
const zip = base + '.zip'
const dmg = base + '.dmg'
const run = (file, ...args) => execFileSync(file, args, { encoding: 'utf8' }).trim()
const hash = (file) =>
  createHash('sha256')
    .update(readFileSync(join(out, file)))
    .digest('hex')
const plist = (key) =>
  run('/usr/libexec/PlistBuddy', '-c', 'Print :' + key, app + '/Contents/Info.plist')
if (
  plist('CFBundleShortVersionString') !== version ||
  plist('CFBundleIdentifier') !== 'com.totallyindecisive.ums'
)
  throw Error('Unexpected Mac bundle')
run('lipo', '-verify_arch', 'arm64', app + '/Contents/MacOS/ums')
run('codesign', '--verify', '--deep', '--strict', app)
const signed = Boolean(process.env.APPLE_SIGNING_IDENTITY)
if (signed) {
  run('spctl', '--assess', '--type', 'execute', app)
  run('xcrun', 'stapler', 'validate', app)
}
const disk = join(bundle, 'dmg', 'Update My Spool_' + version + '_aarch64.dmg')
run('hdiutil', 'verify', disk)
mkdirSync(out, { recursive: true })
copyFileSync(disk, join(out, dmg))
rmSync(join(out, zip), { force: true })
run('ditto', '-c', '-k', '--sequesterRsrc', '--keepParent', app, join(out, zip))
const installer = readFileSync('scripts/install.sh', 'utf8')
  .replace('@VERSION@', version)
  .replace('@SHA256@', hash(zip))
  .replace('@SIGNING@', signed ? 'developer-id' : 'adhoc')
writeFileSync(join(out, 'install.sh'), installer, { mode: 0o755 })
writeFileSync(
  join(out, 'SHA256SUMS'),
  [dmg, zip, 'install.sh'].map((f) => hash(f) + '  ' + f + '\n').join(''),
)
const notice = signed
  ? 'Signed with Developer ID and notarised by Apple.'
  : 'Ad hoc signed for testing. This release has no Apple notarisation and macOS may block it.'
writeFileSync(
  join(out, 'notes.md'),
  notes +
    '\n## Installation\n' +
    notice +
    '\n\n```sh\ncurl -fsSL https://github.com/TotallyIndecisive/UMS/releases/download/' +
    tag +
    '/install.sh | bash\n```\n',
)
console.log('Local release ready in ' + out)

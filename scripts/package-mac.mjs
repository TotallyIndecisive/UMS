import { execFileSync } from 'node:child_process'
import { verify } from './version.mjs'
verify()
if (process.platform !== 'darwin' || process.arch !== 'arm64')
  throw Error('The initial release target is Apple Silicon macOS.')
const signing = [
  'APPLE_CERTIFICATE',
  'APPLE_CERTIFICATE_PASSWORD',
  'APPLE_SIGNING_IDENTITY',
  'APPLE_ID',
  'APPLE_PASSWORD',
  'APPLE_TEAM_ID',
]
const configured = signing.filter((key) => process.env[key])
if (configured.length && configured.length !== signing.length)
  throw Error('Incomplete Apple signing configuration. See docs/releases.md.')
const env = { ...process.env, CI: 'true' }
if (!configured.length) {
  for (const key of signing) delete env[key]
  console.log('Local ad hoc signing. This build will not be notarised.')
}
const config = { bundle: { macOS: { signingIdentity: env.APPLE_SIGNING_IDENTITY || '-' } } }
execFileSync(
  'tauri',
  [
    'build',
    '--bundles',
    'app,dmg',
    '--features',
    'custom-protocol',
    '--config',
    JSON.stringify(config),
  ],
  { env, stdio: 'inherit' },
)

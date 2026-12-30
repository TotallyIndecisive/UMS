import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, copyFileSync, mkdirSync, readFileSync } from 'node:fs'
import { join, delimiter } from 'node:path'
import { homedir } from 'node:os'
import { verify } from './version.mjs'
const { tag, androidCode } = verify()
const env = { ...process.env }
if (process.platform === 'darwin') {
  env.ANDROID_HOME ||= env.ANDROID_SDK_ROOT || join(homedir(), 'Library/Android/sdk')
  env.JAVA_HOME ||= '/Applications/Android Studio.app/Contents/jbr/Contents/Home'
}
if (!env.ANDROID_HOME) throw Error('Set ANDROID_HOME to the installed Android SDK.')
const ndk = join(env.ANDROID_HOME, 'ndk')
if (!env.NDK_HOME) {
  const version = existsSync(join(ndk, '28.2.13676358'))
    ? '28.2.13676358'
    : readdirSync(ndk)
        .filter((name) => /^\d/.test(name))
        .sort((a, b) => a.localeCompare(b, 'en', { numeric: true }))
        .at(-1)
  if (!version) throw Error('Install the Android NDK using Android Studio.')
  env.NDK_HOME = join(ndk, version)
}
if (env.JAVA_HOME) env.PATH = join(env.JAVA_HOME, 'bin') + delimiter + env.PATH
// Modern NDKs ship one LLVM archive indexer for all target ABIs.
const prebuilt = join(env.NDK_HOME, 'toolchains/llvm/prebuilt')
const host = readdirSync(prebuilt).find((name) =>
  existsSync(join(prebuilt, name, 'bin/llvm-ranlib')),
)
if (host) env.TARGET_RANLIB = join(prebuilt, host, 'bin/llvm-ranlib')
const dev = process.argv[2] === 'dev'
const arm64 = process.argv.includes('--tablet')
const args = dev
  ? ['dev', ...process.argv.slice(3)]
  : ['build', '--debug', '--apk', '--ci', '--target', 'aarch64', ...(arm64 ? [] : ['armv7'])]
execFileSync('tauri', ['android', ...args], { env, stdio: 'inherit' })
if (!dev) {
  const dir = 'src-tauri/gen/android/app/build/outputs/apk/universal/debug'
  const metadata = JSON.parse(readFileSync(join(dir, 'output-metadata.json'), 'utf8'))
  if (
    metadata.elements[0].versionCode !== androidCode ||
    'v' + metadata.elements[0].versionName !== tag
  )
    throw Error('Unexpected Android package version')
  const apk = metadata.elements[0].outputFile
  if (!apk) throw Error('No debug APK produced')
  mkdirSync('dist-android', { recursive: true })
  const file = 'dist-android/UMS-' + tag + '-android-' + (arm64 ? 'arm64' : 'arm') + '-debug.apk'
  copyFileSync(join(dir, apk), file)
  console.log('Local test build: ' + file)
}

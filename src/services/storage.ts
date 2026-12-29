import { invoke } from '@tauri-apps/api/core'
import type { Library, Change } from './inventory'
export const mock = ['mock', 'android-mock'].includes(import.meta.env.MODE)
export const android = ['android', 'android-mock'].includes(import.meta.env.MODE)
export async function load(): Promise<Library> {
  if (mock) return (await import('./mock')).read()
  return invoke('library')
}
export async function save(lib: Library, change: Change): Promise<Library> {
  if (mock) return (await import('./mock')).save(lib, change)
  return invoke('change_library', { revision: lib.revision, change })
}
export async function backup(lib: Library, automatic: boolean) {
  if (!mock) return invoke<string | null>('export_library', { automatic })
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([JSON.stringify(lib)], { type: 'application/json' }))
  link.download = 'UMS-sample.json'
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 1000)
  return link.download
}

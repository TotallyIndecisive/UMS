import { invoke } from '@tauri-apps/api/core'
import { mock } from './storage'
type Status = {
  role: string
  warning?: string
  ip?: string
  invite?: string
  pending?: string
  last?: string
  paused?: boolean
  count?: number
  conflicts?: string[]
}
export const sync = $state({ info: { role: '' } as Status, busy: false, error: '' })
export async function runSync(op = 'status', arg: unknown = null) {
  if (mock || sync.busy) return
  sync.busy = true
  try {
    const info = await invoke<Status>('library_sync', { op, arg })
    sync.info = info
    sync.error = info.warning || ''
  } catch (e) {
    if (op === 'sync') {
      try {
        sync.info = await invoke<Status>('library_sync', { op: 'status', arg: null })
      } catch {}
    }
    sync.error = String(e)
  } finally {
    sync.busy = false
  }
}
export function monitor() {
  if (mock) return
  runSync()
  const timer = setInterval(() => {
    const { role, paused, conflicts, invite } = sync.info
    if (conflicts?.length) return
    if (role === 'client' || role === 'joining') {
      if (!paused) runSync('sync')
    } else if (role === 'host' || invite) runSync()
  }, 8000)
  return () => clearInterval(timer)
}

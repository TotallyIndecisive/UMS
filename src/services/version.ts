import { version } from '../../package.json'

export const appVersion = version
export function isNewer(latest: string) {
  const installed = appVersion.split('.').map(Number)
  const available = latest.split('.').map(Number)
  const index = available.findIndex((part, i) => part !== installed[i])
  return index >= 0 && available[index] > installed[index]
}

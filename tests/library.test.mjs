import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  newSpool,
  stats,
  grouped,
  uniqueName,
  low,
  readBackup,
  empty,
  money,
} from '../src/services/inventory.ts'

test('stable identity and case-insensitive duplicate numbering', () => {
  const a = { ...newSpool(), name: 'Blue' }
  const b = { ...newSpool(), name: 'Blue (2)' }
  assert.equal(uniqueName([a, b], 'Blue', a.id), 'Blue')
  assert.equal(uniqueName([a, b], ' Blue (2) ', 'new'), 'Blue (3)')
  assert.equal(uniqueName([a, b], 'blue', 'new'), 'blue (3)')
})
test('material grouping, search, low threshold and proportional value', () => {
  const a = { ...newSpool(), name: 'Blue', remaining: 200000, cost: 1999 }
  const b = { ...newSpool(), name: 'Black', material: 'PETG Basic', remaining: 200001 }
  assert.equal(low(a), true)
  assert.equal(low(b), false)
  assert.equal(grouped([a, b], 'Critically low', 'BAMBU')[0][1].length, 1)
  assert.equal(grouped([a, b], 'PETG', 'bla')[0][1][0], b)
  assert.equal(grouped([a, b], 'All', '').length, 2)
  const totals = stats([a, b])
  assert.equal(totals.remaining, 400001)
  assert.equal(money(totals.cost, empty().prefs), '£4.00')
})
test('previous Mac library uses kg for capacity, grams for remaining, preserves ids and excludes account data', () => {
  const source = {
    filaments: [
      { name: 'White', id: 'old', weightBoughtKg: 0.75, remainingG: 123.456, cost: 14.99 },
    ],
    settings: { secret: 'ignore' },
  }
  const lib = readBackup(JSON.stringify(source), empty().prefs)
  assert.equal(lib.spools[0].id, 'old')
  assert.equal(lib.spools[0].capacity, 750000)
  assert.equal(lib.spools[0].cost, 1499)
  assert.equal(lib.history[0].balance, 123456)
  assert.ok(!JSON.stringify(lib).includes('ignore'))
  assert.throws(() => readBackup('{}', empty().prefs))
})

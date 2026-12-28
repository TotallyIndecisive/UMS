// Minimal TLS fixture for the read-only MQTT session. No real printer credentials.
import { createServer } from 'node:tls'
import { execFileSync, spawn } from 'node:child_process'
import { readFileSync, mkdtempSync, rmSync } from 'node:fs'
import { once } from 'node:events'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import assert from 'node:assert/strict'
const dir = mkdtempSync(join(tmpdir(), 'ums-lan-'))
const key = join(dir, 'key.pem'),
  cert = join(dir, 'cert.pem')
const topic = 'device/TEST123456/report'
function report(fields) {
  const data = Buffer.from(JSON.stringify({ print: { command: 'push_status', ...fields } }))
  const length = data.length + topic.length + 2
  assert.ok(length < 128)
  return Buffer.concat([Buffer.from([48, length, 0, topic.length]), Buffer.from(topic), data])
}
let server
try {
  execFileSync(
    'openssl',
    [
      'req',
      '-x509',
      '-newkey',
      'rsa:2048',
      '-nodes',
      '-keyout',
      key,
      '-out',
      cert,
      '-days',
      '1',
      '-subj',
      '/CN=TestPrinter',
    ],
    { stdio: 'ignore' },
  )
  server = createServer({ key: readFileSync(key), cert: readFileSync(cert) }, (socket) => {
    let input = Buffer.alloc(0)
    socket.on('data', (chunk) => {
      input = Buffer.concat([input, chunk])
      while (input.length >= 2 && input.length >= input[1] + 2) {
        const packet = input.subarray(0, input[1] + 2)
        input = input.subarray(packet.length)
        switch (packet[0]) {
          case 16:
            assert.ok(packet.includes('bblp') && packet.includes('12345678'))
            socket.write(Buffer.from([32, 2, 0, 0]))
            break
          case 130:
            assert.ok(packet.includes(topic))
            socket.write(Buffer.from([144, 3, 0, 1, 0]))
            break
          case 48:
            assert.ok(packet.includes('pushall'))
            socket.write(report({ gcode_state: 'RUNNING', nozzle_temper: 215, bed_temper: 53 }))
            socket.write(report({ bed_temper: 55, ams: { ams_exist_bits: '0' } }))
            break
          default:
            throw Error('Unexpected command')
        }
      }
    })
  })
  server.listen(8883, '127.0.0.1')
  await once(server, 'listening')
  const test = spawn(
    'cargo',
    ['test', '--manifest-path', 'src-tauri/Cargo.toml', 'simulated_lan', '--', '--ignored'],
    { stdio: 'inherit' },
  )
  const [code] = await once(test, 'exit')
  assert.equal(code, 0)
} finally {
  server?.close()
  rmSync(dir, { recursive: true, force: true })
}

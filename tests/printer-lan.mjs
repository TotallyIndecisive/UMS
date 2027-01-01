// Minimal TLS fixture for the MQTT monitor, external spools and AMS tray settings. No real printer credentials.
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
  const size = length < 128 ? [length] : [128 | (length & 127), length >> 7]
  return Buffer.concat([Buffer.from([48, ...size, 0, topic.length]), Buffer.from(topic), data])
}
let server,
  connection = 0,
  writes = 0,
  moves = 0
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
      '/CN=TEST123456',
    ],
    { stdio: 'ignore' },
  )
  server = createServer({ key: readFileSync(key), cert: readFileSync(cert) }, (socket) => {
    const index = connection++
    const ams = index >= 4 && index <= 8
    let moved = false
    const unit = index === 8 ? 1 : 0
    const slot = index === 8 ? 2 : index - 4
    let input = Buffer.alloc(0)
    socket.on('data', (chunk) => {
      input = Buffer.concat([input, chunk])
      while (input.length >= 2) {
        const header = input[1] & 128 ? 3 : 2
        if (input.length < header) return
        const length = header + (input[1] & 127) + (header === 3 ? input[2] * 128 : 0)
        if (input.length < length) return
        const packet = input.subarray(0, length)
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
            assert.ok(packet.includes('device/TEST123456/request'))
            if (index >= 9 && index !== 11) {
              const mini = index === 9 || index === 10
              const loading = index === 10
              const status = (done) =>
                report({
                  gcode_state: 'IDLE',
                  ams_status: 0,
                  ...(mini
                    ? {
                        hw_switch_state: String(Number(done === loading)),
                        ams: { tray_now: loading ? '255' : '254', ams_exist_bits: '0' },
                      }
                    : {
                        device: {
                          extruder: {
                            info: [
                              { id: 0, snow: 65280 },
                              { id: 1, snow: done ? 2 : 65535 },
                            ],
                          },
                        },
                        ams: {
                          ams_exist_bits: '1',
                          tray_exist_bits: '4',
                          ams: [
                            {
                              id: 0,
                              info: '03',
                              tray: [{ id: 2, tag_uid: 'abc', tray_type: 'PLA' }],
                            },
                          ],
                        },
                      }),
                })
              if (packet.includes('pushall')) {
                socket.write(
                  moved && mini
                    ? report({ nozzle_temper: 158, nozzle_target_temper: 0 })
                    : status(moved),
                )
                break
              }
              const cmd = JSON.parse(packet.subarray(packet.indexOf(123)).toString()).print
              assert.equal(cmd.command, 'ams_change_filament')
              assert.equal(cmd.ams_id, mini ? 255 : 0)
              assert.equal(cmd.slot_id, mini ? (loading ? 0 : 255) : 2)
              assert.equal(cmd.target, mini ? 255 : 2)
              assert.equal(cmd.extruder_id, mini ? undefined : 1)
              assert.equal(cmd.tar_temp, 210)
              assert.equal(moved, false)
              moved = true
              moves++
              socket.write(report({ ...cmd, result: 'success' }))
              socket.write(status(true))
              setTimeout(
                () =>
                  socket.write(
                    mini ? report({ nozzle_temper: 151, nozzle_target_temper: 0 }) : status(true),
                  ),
                2300,
              )
              break
            }
            if (packet.includes('ams_filament_setting')) {
              writes++
              const cmd = JSON.parse(packet.subarray(packet.indexOf(123)).toString()).print
              assert.equal(cmd.ams_id, ams ? unit : index === 3 ? 254 : 255)
              assert.equal(cmd.tray_id, ams ? slot : 254)
              assert.equal(cmd.slot_id, ams ? slot : 0)
              assert.equal(cmd.tray_color, index === 11 ? 'DD1122FF' : '1188EEFF')
              assert.equal(cmd.tray_type, 'PLA')
              assert.equal(cmd.tray_info_idx, 'GFL99')
              assert.equal(cmd.nozzle_temp_min, 190)
              assert.equal(cmd.nozzle_temp_max, 230)
              if (ams)
                socket.write(
                  report({
                    ams: {
                      ams: [
                        {
                          id: String(unit),
                          tray: [{ ...cmd, command: undefined, id: String(slot) }],
                        },
                      ],
                    },
                  }),
                )
              else if (index === 3)
                socket.write(report({ vir_slot: [{ ...cmd, command: undefined, id: 254 }] }))
              else
                socket.write(
                  report({ command: cmd.command, sequence_id: cmd.sequence_id, result: 'SUCCESS' }),
                )
              break
            }
            assert.ok(packet.includes('pushall'))
            if (index) {
              socket.write(
                report({
                  gcode_state: 'IDLE',
                  hw_switch_state: 1,
                  vir_slot: [{ id: 255 }, { id: 254 }],
                  ams: {
                    ams_exist_bits: '3',
                    tray_exist_bits: 'ff',
                    ams: [0, 1].map((id) => ({
                      id: String(id),
                      info: '03',
                      tray: [0, 1, 2, 3].map((n) => ({
                        id: String(n),
                        tag_uid: '0000000000000000',
                      })),
                    })),
                  },
                }),
              )
              break
            }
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
  assert.equal(writes, 9)
  assert.equal(moves, 3)
} finally {
  server?.close()
  rmSync(dir, { recursive: true, force: true })
}

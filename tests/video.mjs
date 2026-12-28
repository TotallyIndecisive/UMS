// Loopback-only Bambu TLS and interleaved H.264 RTSP fixtures.
import tls from 'node:tls'
import net from 'node:net'
import { execFileSync, spawn } from 'node:child_process'
import { readFileSync, mkdtempSync, rmSync } from 'node:fs'
import { once } from 'node:events'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import assert from 'node:assert/strict'
const dir = mkdtempSync(join(tmpdir(), 'ums-video-'))
const key = join(dir, 'key.pem'),
  cert = join(dir, 'cert.pem')
const servers = []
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
  const options = { key: readFileSync(key), cert: readFileSync(cert) }
  const sample = execFileSync('ffmpeg', [
    '-loglevel',
    'error',
    '-f',
    'lavfi',
    '-i',
    'color=red:s=96x64',
    '-frames:v',
    '1',
    '-c:v',
    'libx264',
    '-f',
    'h264',
    'pipe:1',
  ])
  const units = sample
    .toString('latin1')
    .split(/\x00\x00\x00?\x01/)
    .filter(Boolean)
    .map((s) => Buffer.from(s, 'latin1'))
  function serve(socket) {
    let data = '',
      interval
    socket.on('error', () => {})
    socket.on('close', () => clearInterval(interval))
    socket.on('data', (chunk) => {
      data += chunk.toString()
      while (data.includes('\r\n\r\n')) {
        const end = data.indexOf('\r\n\r\n')
        const request = data.slice(0, end)
        data = data.slice(end + 4)
        const method = request.split(' ')[0]
        let headers = 'Session: 1234\r\n',
          body = ''
        if (method === 'OPTIONS') headers += 'Public: OPTIONS, DESCRIBE, SETUP, PLAY, TEARDOWN\r\n'
        if (method === 'DESCRIBE') {
          headers += 'Content-Type: application/sdp\r\n'
          body =
            'v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=Camera\r\nt=0 0\r\nm=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=control:track1\r\n'
        }
        if (method === 'SETUP') headers += 'Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n'
        socket.write(
          'RTSP/1.0 200 OK\r\nCSeq: ' +
            request.match(/CSeq: (\d+)/i)?.[1] +
            '\r\n' +
            headers +
            'Content-Length: ' +
            body.length +
            '\r\n\r\n' +
            body,
        )
        if (method === 'PLAY') {
          let seq = 0,
            time = 0
          interval = setInterval(() => {
            time += 3600
            for (const unit of units) {
              const h = Buffer.alloc(16)
              h[0] = 36
              h.writeUInt16BE(unit.length + 12, 2)
              h[4] = 128
              h[5] = unit === units.at(-1) ? 224 : 96
              h.writeUInt16BE(seq++, 6)
              h.writeUInt32BE(time, 8)
              h.writeUInt32BE(1, 12)
              socket.write(Buffer.concat([h, unit]))
            }
          }, 40)
        }
      }
    })
  }
  const env = { ...process.env }
  for (const kind of ['mini', 'rtsp', 'rtsps']) {
    const server =
      kind === 'mini'
        ? tls.createServer(options, (s) => {
            s.on('error', () => {})
            s.once('data', (login) => {
              assert.equal(login.length, 80)
              assert.equal(login.toString('ascii', 16, 20), 'bblp')
              assert.equal(login.toString('ascii', 48, 56), '12345678')
              const timer = setInterval(() => {
                s.write(Buffer.from([4, ...Array(15).fill(0), 255, 216, 255, 217]))
              }, 100)
              s.on('close', () => clearInterval(timer))
            })
          })
        : kind === 'rtsp'
          ? net.createServer(serve)
          : tls.createServer(options, serve)
    servers.push(server)
    server.listen(kind === 'mini' ? 6000 : 0, '127.0.0.1')
    await once(server, 'listening')
    env[kind] = String(server.address().port)
  }
  const child = spawn(
    'cargo',
    [
      'test',
      '--manifest-path',
      'src-tauri/Cargo.toml',
      'fixture_video',
      '--',
      '--ignored',
      '--nocapture',
    ],
    { env, stdio: 'inherit' },
  )
  assert.equal((await once(child, 'exit'))[0], 0)
} finally {
  servers.forEach((s) => s.close())
  rmSync(dir, { recursive: true, force: true })
}

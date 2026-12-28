use super::*;
use std::{
    io::{BufReader, Read},
    net::TcpStream,
    process::{Command, Stdio},
    time::Instant,
};
use tauri::ipc::Response;
type Reply<T> = std::result::Result<T, String>;
fn snapshot(app: &tauri::AppHandle, serial: &str) -> Reply<(Profile, Value)> {
    let fleet = app.state::<Fleet>();
    let guard = fleet.0.lock().unwrap();
    let worker = guard
        .iter()
        .flatten()
        .find(|w| w.profile.serial == serial)
        .ok_or("Select a printer.")?;
    let status = worker.status.lock().unwrap().clone();
    Ok((worker.profile.clone(), status))
}
fn local(mut d: Profile, s: &Value) -> Reply<Profile> {
    if d.ip.is_empty() {
        d.ip = text(&s["localIp"])
    }
    if !cameras::private(&d.ip) {
        return Err("Waiting for a local address. Set the printer IP in Connection settings or check Wi-Fi.".into());
    }
    if d.mode == "Cloud" {
        if d.secret.is_empty() {
            return Err("Reconnect Bambu Cloud first.".into());
        }
        let data = transport::api(&d.secret, d.china, "iot-service/api/user/bind")
            .ok_or("Check the Bambu Cloud connection.")?;
        d.secret = array(&data["devices"])
            .iter()
            .find(|v| v["dev_id"] == d.serial)
            .map(|v| text(&v["dev_access_code"]))
            .unwrap_or_default();
    }
    if d.secret.len() != 8 || !d.secret.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Printer access code unavailable. Check connection settings.".into());
    }
    Ok(d)
}
#[tauri::command]
pub async fn preview(app: tauri::AppHandle, serial: String) -> Reply<Response> {
    let (d, s) = snapshot(&app, &serial)?;
    tauri::async_runtime::spawn_blocking(move || {
        let d = local(d, &s)?;
        transport::preview(&d, &s)
            .map(Response::new)
            .ok_or_else(|| {
                "Print file unavailable over local Wi-Fi. Open the sliced file instead.".to_string()
            })
    })
    .await
    .map_err(|e| e.to_string())?
}

// Keep only the newest frame. A missing viewer heartbeat also shuts down FFmpeg after a reload.
struct Feed {
    session: String,
    last: Mutex<Instant>,
    frame: Mutex<Reply<Vec<u8>>>,
    stopped: AtomicBool,
}
impl Feed {
    fn active(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && self.last.lock().unwrap().elapsed() < Duration::from_secs(5)
    }
    fn push(&self, frame: Vec<u8>) {
        *self.frame.lock().unwrap() = Ok(frame)
    }
}
#[derive(Default)]
pub struct Viewer(Mutex<Option<Arc<Feed>>>);
#[tauri::command]
pub fn stop_camera(viewer: tauri::State<Viewer>, session: String) {
    let mut guard = viewer.0.lock().unwrap();
    if let Some(feed) = guard.take_if(|v| v.session == session) {
        feed.stopped.store(true, Ordering::Release)
    }
}
#[tauri::command]
pub fn camera_frame(viewer: tauri::State<Viewer>, session: String) -> Reply<Response> {
    let guard = viewer.0.lock().unwrap();
    let feed = guard
        .as_ref()
        .filter(|v| v.session == session)
        .ok_or("Viewer closed.")?;
    *feed.last.lock().unwrap() = Instant::now();
    let mut frame = feed.frame.lock().unwrap();
    match &mut *frame {
        Ok(bytes) => Ok(Response::new(std::mem::take(bytes))),
        Err(e) => Err(e.clone()),
    }
}
#[tauri::command]
pub fn start_camera(
    app: tauri::AppHandle,
    serial: String,
    source: String,
    session: String,
) -> Reply<()> {
    let (d, s) = snapshot(&app, &serial)?;
    let feed = Arc::new(Feed {
        session,
        last: Mutex::new(Instant::now()),
        frame: Mutex::new(Ok(vec![])),
        stopped: AtomicBool::new(false),
    });
    if let Some(old) = app
        .state::<Viewer>()
        .0
        .lock()
        .unwrap()
        .replace(feed.clone())
    {
        old.stopped.store(true, Ordering::Release)
    }
    thread::spawn(move || {
        if let Err(e) = stream(d, s, &source, &feed) {
            *feed.frame.lock().unwrap() = Err(e)
        }
    });
    Ok(())
}
fn escape(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn stream(d: Profile, s: Value, source: &str, feed: &Feed) -> Reply<()> {
    if source != "builtin" {
        let c = d
            .cameras
            .iter()
            .find(|c| c.id == source && cameras::private(&c.ip))
            .ok_or("Select a saved camera.")?;
        let url = format!(
            "rtsp://{}:{}@{}:554/stream{}",
            escape(&c.user),
            escape(&c.password),
            c.ip,
            if c.standard { 2 } else { 1 }
        );
        return rtsp(&url, feed);
    }
    if d.model == "X2D" && s["videoDisabled"] == true {
        return Err(
            "Enable LAN Only Liveview under General on the X2D. Leave Cloud mode unchanged.".into(),
        );
    }
    let d = local(d, &s)?;
    if !feed.active() {
        return Ok(());
    }
    if d.model == "A1 mini" {
        return mini(&d, feed).map_err(|_e| {
            #[cfg(test)]
            eprintln!("mini reader {}", _e);
            "Check the A1 mini IP, serial and access code. Close any other camera viewer.".into()
        });
    }
    rtsp(
        &format!(
            "rtsps://bblp:{}@{}:322/streaming/live/1",
            escape(&d.secret),
            d.ip
        ),
        feed,
    )
}
const LIMIT: usize = 8 * 1024 * 1024;
fn mini_frame(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut header = [0; 16];
    reader.read_exact(&mut header)?;
    let n = u32::from_le_bytes(header[..4].try_into()?) as usize;
    if !(4..=LIMIT).contains(&n) {
        return Err("Invalid frame length".into());
    }
    let mut frame = vec![0; n];
    reader.read_exact(&mut frame)?;
    if !frame.starts_with(&[255, 216]) || !frame.ends_with(&[255, 217]) {
        return Err("Invalid JPEG".into());
    }
    Ok(frame)
}
fn mini(d: &Profile, feed: &Feed) -> Result<()> {
    let sock =
        TcpStream::connect_timeout(&format!("{}:6000", d.ip).parse()?, Duration::from_secs(6))?;
    sock.set_read_timeout(Some(Duration::from_secs(10)))?;
    sock.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut tls = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()?
        .connect(&d.ip, sock)?;
    let cert = tls
        .peer_certificate()?
        .ok_or("Missing certificate")?
        .to_der()?;
    // Common Name OID followed by a short ASN.1 string containing the printer serial.
    if !cert.windows(7 + d.serial.len()).any(|w| {
        w.starts_with(&[6, 3, 85, 4, 3])
            && matches!(w[5], 12 | 19 | 22)
            && w[6] as usize == d.serial.len()
            && w[7..] == *d.serial.as_bytes()
    }) {
        return Err("Wrong printer".into());
    }
    let mut packet = [0u8; 80];
    packet[0] = 64;
    packet[5] = 0x30;
    packet[16..20].copy_from_slice(b"bblp");
    packet[48..56].copy_from_slice(d.secret.as_bytes());
    tls.write_all(&packet)?;
    while feed.active() {
        feed.push(mini_frame(&mut tls)?)
    }
    Ok(())
}
fn rtsp(url: &str, feed: &Feed) -> Reply<()> {
    let bin = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .ok_or("Install FFmpeg with brew install ffmpeg for local video.")?;
    let encrypted = url.starts_with("rtsps:");
    let options = if encrypted {
        "option tls_verify 0\n"
    } else {
        ""
    };
    let input=format!("ffconcat version 1.0\nfile '{url}'\noption rtsp_transport tcp\n{options}option timeout 8000000\n");
    let mut child = Command::new(bin)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "pipe,tcp,tls,rtp,udp,rtsp,rtsps",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            "pipe:0",
            "-an",
            "-r",
            "10",
            "-vf",
            r"scale=min(1280\,iw):-2",
            "-q:v",
            "6",
            "-f",
            "mjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Unable to start FFmpeg.")?;
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let last = Mutex::new(Instant::now());
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Acquire)
                && feed.active()
                && last.lock().unwrap().elapsed() < Duration::from_secs(16)
            {
                thread::sleep(Duration::from_millis(120))
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        let mut buf = [0; 16384];
        let mut frame = Vec::new();
        'read: while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 || !feed.active() {
                break;
            }
            for b in &buf[..n] {
                frame.push(*b);
                if frame.len() > LIMIT {
                    break 'read;
                }
                if frame.ends_with(&[255, 217]) {
                    if !frame.starts_with(&[255, 216]) {
                        break 'read;
                    }
                    feed.push(std::mem::take(&mut frame));
                    *last.lock().unwrap() = Instant::now();
                }
            }
        }
        done.store(true, Ordering::Release);
    });
    Err(if encrypted {
        "X2D stream unavailable. Check local live view and Wi-Fi."
    } else {
        "Check the camera IP, Tapo Camera Account, stream quality and Wi-Fi."
    }
    .into())
}
#[test]
fn framing() {
    let mut data = vec![0; 16];
    data[0] = 4;
    data.extend([255, 216, 255, 217]);
    assert!(mini_frame(&mut &data[..]).is_ok());
    data[3] = 255;
    assert!(mini_frame(&mut &data[..]).is_err());
    assert_eq!(escape("p@ss:'\n"), "p%40ss%3A%27%0A");
}
#[test]
#[ignore = "requires saved local printer connections"]
fn live_video() -> Result<()> {
    let profiles: Vec<Profile> =
        serde_json::from_slice(&fs::read(std::env::var("UMS_TEST_PROFILE")?)?)?;
    for d in profiles {
        d.validate()?;
        let mut s = json!({});
        if d.mode == "Cloud" {
            let begin = Instant::now();
            let _ = transport::listen(&d, |report| {
                if let Some(p) = report {
                    report::merge(&mut s, &p);
                }
                s["localIp"].is_null() && begin.elapsed() < Duration::from_secs(12)
            });
        }
        let feed = Arc::new(Feed {
            session: String::new(),
            last: Mutex::new(Instant::now()),
            frame: Mutex::new(Ok(vec![])),
            stopped: AtomicBool::new(false),
        });
        let reader = feed.clone();
        let name = d.model.clone();
        let handle = thread::spawn(move || stream(d, s, "builtin", &reader));
        let mut received = false;
        for _ in 0..300 {
            *feed.last.lock().unwrap() = Instant::now();
            received = feed
                .frame
                .lock()
                .unwrap()
                .as_ref()
                .is_ok_and(|v| v.len() > 4);
            if received || handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        feed.stopped.store(true, Ordering::Release);
        let result = handle.join().unwrap();
        if received {
            println!("{name} received frame")
        } else {
            println!("{name} no frame {result:?}")
        }
    }
    Ok(())
}

#[test]
#[ignore = "run via npm run test:video with the loopback fixture"]
fn fixture_video() {
    for kind in ["mini", "rtsp", "rtsps"] {
        let viewer = Arc::new(Feed {
            session: kind.into(),
            last: Mutex::new(Instant::now()),
            frame: Mutex::new(Ok(vec![])),
            stopped: AtomicBool::new(false),
        });
        let stream = viewer.clone();
        let handle = thread::spawn(move || {
            if kind == "mini" {
                let d = Profile {
                    serial: "TEST123456".into(),
                    ip: "127.0.0.1".into(),
                    secret: "12345678".into(),
                    name: "Test".into(),
                    uid: String::new(),
                    china: false,
                    mode: "LAN".into(),
                    model: "A1 mini".into(),
                    cameras: vec![],
                };
                mini(&d, &stream).map_err(|e| e.to_string())
            } else {
                let port = std::env::var(kind).unwrap().parse::<u16>().unwrap();
                rtsp(
                    &format!("{kind}://test:test@127.0.0.1:{port}/stream1"),
                    &stream,
                )
            }
        });
        let mut received = false;
        for _ in 0..150 {
            *viewer.last.lock().unwrap() = Instant::now();
            received = viewer
                .frame
                .lock()
                .unwrap()
                .as_ref()
                .is_ok_and(|v| v.starts_with(&[255, 216]) && v.ends_with(&[255, 217]));
            if received || handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        viewer.stopped.store(true, Ordering::Release);
        let result = handle.join().unwrap();
        assert!(received, "{kind} {result:?}");
        println!("{kind} received a frame");
    }
}

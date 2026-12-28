use super::*;
use bytes::BytesMut;
use mqttbytes::{v4::*, QoS};
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    process::{Command, Stdio},
    time::Instant,
};

// Pass credentials on stdin, never in process arguments. Disable user curl defaults.
fn transfer(url: &str, credential: &str, local: bool) -> Option<Vec<u8>> {
    if credential.contains(['\r', '\n', '"', '\\']) {
        return None;
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--max-time",
        "20",
        "--connect-timeout",
        "6",
        "--max-filesize",
        "134217728",
        "--config",
        "-",
    ]);
    let cfg = if local {
        cmd.args([
            "--insecure",
            "--ftp-skip-pasv-ip",
            "--noproxy",
            "*",
            "--ssl-reqd",
        ]);
        format!("user = \"bblp:{credential}\"\n")
    } else {
        format!("header = \"Authorization: Bearer {credential}\"\n")
    };
    let mut proc = cmd
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    proc.stdin.take()?.write_all(cfg.as_bytes()).ok()?;
    let result = proc.wait_with_output().ok()?;
    result.status.success().then_some(result.stdout)
}
pub fn api(token: &str, china: bool, path: &str) -> Option<Value> {
    let domain = if china { "cn" } else { "com" };
    serde_json::from_slice(&transfer(
        &format!("https://api.bambulab.{domain}/v1/{path}"),
        token,
        false,
    )?)
    .ok()
}
fn files<'a>(d: &'a Profile, job: &Value, preview: bool) -> impl Iterator<Item = Vec<u8>> + 'a {
    let file = text(&job["file"]);
    let title = text(&job["title"]);
    let mut paths = vec![];
    if file.ends_with(".3mf") || preview && file.ends_with(".gcode") {
        let path = file
            .trim_start_matches('/')
            .trim_start_matches("mnt/")
            .trim_start_matches("sdcard/");
        paths.push(path.to_owned());
        paths.push(format!(
            "cache/{}",
            path.rsplit('/').next().unwrap_or_default()
        ));
    }
    if !title.contains('/') && !title.is_empty() {
        for ext in [".gcode.3mf", ".3mf"] {
            for prefix in ["cache/", ""] {
                paths.push(format!("{prefix}{title}{ext}"))
            }
        }
    }
    paths.dedup();
    paths.into_iter().filter_map(move |path| {
        if path.contains("..") {
            return None;
        }
        let encoded: String = path
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"/.-_".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        transfer(&format!("ftps://{}:990/{encoded}", d.ip), &d.secret, true)
    })
}
pub fn preview(d: &Profile, job: &Value) -> Option<Vec<u8>> {
    files(d, job, true).next()
}
pub fn slice(d: &Profile, job: &Value) -> Option<String> {
    for buf in files(d, job, false) {
        let mut file = tempfile::NamedTempFile::new().ok()?;
        file.write_all(&buf).ok()?;
        let mut child = Command::new("/usr/bin/unzip")
            .arg("-p")
            .arg(file.path())
            .arg("Metadata/slice_info.config")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut out = String::new();
        let read = child
            .stdout
            .take()?
            .take(2_000_000)
            .read_to_string(&mut out);
        let ok = child.wait().ok()?.success();
        if ok && read.is_ok() && out.len() < 2_000_000 {
            return Some(out);
        }
    }
    None
}

pub fn listen(d: &Profile, mut event: impl FnMut(Option<Value>) -> bool) -> Result<()> {
    let local = d.mode == "LAN";
    let host = if local {
        &d.ip
    } else if d.china {
        "cn.mqtt.bambulab.com"
    } else {
        "us.mqtt.bambulab.com"
    };
    let mut socket = None;
    for addr in (host, 8883).to_socket_addrs()? {
        if let Ok(s) = TcpStream::connect_timeout(&addr, Duration::from_secs(6)) {
            socket = Some(s);
            break;
        }
    }
    let socket = socket.ok_or("Printer network unavailable")?;
    socket.set_read_timeout(Some(Duration::from_secs(8)))?;
    socket.set_write_timeout(Some(Duration::from_secs(8)))?;
    let mut tls = native_tls::TlsConnector::builder();
    // Bambu LAN endpoints use device certificates on a private network.
    if local {
        tls.danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true);
    }
    let mut stream = tls.build()?.connect(host, socket)?;
    stream
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut packet = BytesMut::new();
    let mut connect = Connect::new(format!(
        "ums-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..14]
    ));
    connect.keep_alive = 40;
    connect.set_login(
        if local {
            "bblp".into()
        } else {
            format!("u_{}", d.uid)
        },
        d.secret.clone(),
    );
    connect
        .write(&mut packet)
        .map_err(|_| "Invalid MQTT packet")?;
    stream.write_all(&packet.split())?;
    let topic = format!("device/{}/report", d.serial);
    let request = format!("device/{}/request", d.serial);
    let mut buf = BytesMut::new();
    let mut chunk = [0; 16384];
    let mut ping = Instant::now();
    let mut full = None;
    let mut seen = Instant::now();
    while event(None) {
        if seen.elapsed().as_secs() > 100 {
            return Err("No fresh status".into());
        }
        if ping.elapsed().as_secs() > 18 {
            stream.write_all(&[192, 0])?;
            ping = Instant::now()
        }
        if full.is_some_and(|t: Instant| t.elapsed().as_secs() > 60) {
            refresh(&request, &mut packet)?;
            stream.write_all(&packet.split())?;
            full = Some(Instant::now());
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.into()),
        }
        loop {
            match mqttbytes::v4::read(&mut buf, 4 * 1024 * 1024) {
                Err(mqttbytes::Error::InsufficientBytes(_)) => break,
                Err(_) => return Err("Invalid MQTT response".into()),
                Ok(Packet::ConnAck(ack)) => {
                    if ack.code != ConnectReturnCode::Success {
                        return Err("Sign-in rejected".into());
                    }
                    let mut sub = Subscribe::new(&topic, QoS::AtMostOnce);
                    sub.pkid = 1;
                    sub.write(&mut packet).map_err(|_| "Invalid MQTT packet")?;
                }
                Ok(Packet::SubAck(ack)) => {
                    if !matches!(
                        ack.return_codes.first(),
                        Some(SubscribeReasonCode::Success(_))
                    ) {
                        return Err("Subscription rejected".into());
                    }
                    refresh(&request, &mut packet)?;
                    full = Some(Instant::now());
                }
                Ok(Packet::Publish(p)) if p.topic == topic => {
                    if let Ok(mut msg) = serde_json::from_slice::<Value>(&p.payload) {
                        let report = msg["print"].take();
                        if report.is_object()
                            && (report["command"] == "push_status"
                                || report["gcode_state"].is_string())
                        {
                            seen = Instant::now();
                            if !event(Some(report)) {
                                return Ok(());
                            }
                        }
                    }
                }
                Ok(Packet::Disconnect) => return Err("Broker disconnected".into()),
                _ => {}
            }
            if !packet.is_empty() {
                stream.write_all(&packet.split())?
            }
        }
    }
    Ok(())
}
fn refresh(topic: &str, buf: &mut BytesMut) -> Result<()> {
    Publish::new(
        topic,
        QoS::AtMostOnce,
        br#"{"pushing":{"sequence_id":"0","command":"pushall"}}"#.to_vec(),
    )
    .write(buf)
    .map_err(|_| "Invalid status request")?;
    Ok(())
}

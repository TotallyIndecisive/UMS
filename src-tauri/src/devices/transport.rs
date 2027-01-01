use super::*;
use bytes::BytesMut;
use mqttbytes::{v4::*, QoS};
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Instant,
};

pub fn api(token: &str, china: bool, path: &str) -> Option<Value> {
    let domain = if china { "cn" } else { "com" };
    crate::http::json(
        &format!("https://api.bambulab.{domain}/v1/{path}"),
        Some(token),
    )
}
fn paths(job: &Value, preview: bool) -> Vec<String> {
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
    paths
}
#[cfg(not(target_os = "android"))]
fn files<'a>(d: &'a Profile, job: &Value, preview: bool) -> impl Iterator<Item = Vec<u8>> + 'a {
    paths(job, preview).into_iter().filter_map(move |path| {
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
        crate::platform::printer_file(&format!("ftps://{}:990/{encoded}", d.ip), &d.secret)
    })
}
pub fn preview(d: &Profile, job: &Value) -> Option<Vec<u8>> {
    #[cfg(target_os = "android")]
    return crate::platform::android::preview(&d.ip, &d.secret, paths(job, true));
    #[cfg(not(target_os = "android"))]
    files(d, job, true).next()
}
pub fn slice(d: &Profile, job: &Value) -> Option<String> {
    #[cfg(target_os = "android")]
    return crate::platform::android::slice(&d.ip, &d.secret, paths(job, false));
    #[cfg(not(target_os = "android"))]
    files(d, job, false).find_map(|buf| slice_metadata(&buf))
}
#[cfg(not(target_os = "android"))]
fn slice_metadata(buf: &[u8]) -> Option<String> {
    const LIMIT: u64 = 2_000_000;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(buf)).ok()?;
    let file = archive.by_name("Metadata/slice_info.config").ok()?;
    if file.size() >= LIMIT {
        return None;
    }
    let mut xml = String::new();
    file.take(LIMIT).read_to_string(&mut xml).ok()?;
    (xml.len() < LIMIT as usize).then_some(xml)
}

#[cfg(not(target_os = "android"))]
#[test]
fn slice_metadata_is_bounded() {
    for size in [26, 2_000_000] {
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive
            .start_file(
                "Metadata/slice_info.config",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        archive.write_all(&vec![b'x'; size]).unwrap();
        let data = archive.finish().unwrap().into_inner();
        assert_eq!(slice_metadata(&data).is_some(), size < 2_000_000);
    }
    assert!(slice_metadata(b"invalid").is_none());
}

pub fn listen(d: &Profile, event: impl FnMut(Option<Value>) -> bool) -> Result<()> {
    session(d, event, None)
}
pub(super) trait LocalWrite {
    fn check(&self) -> Result<()>;
    fn refresh(&mut self) -> bool;
    fn on_report(&mut self, report: &Value, model: &str) -> Result<Option<Value>>;
    fn confirmed(&self) -> bool;
}
pub(super) fn session(
    d: &Profile,
    mut event: impl FnMut(Option<Value>) -> bool,
    mut change: Option<&mut dyn LocalWrite>,
) -> Result<()> {
    if change.is_some() && d.mode != "LAN" {
        return Err("Local connection required.".into());
    }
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
    if change.is_some() {
        check_serial(&stream, d)?
    }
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
    // External spool switches sometimes change without a matching tray event.
    let refresh_period = if local && d.model == "A1 mini" && change.is_none() {
        Duration::from_secs(8)
    } else {
        Duration::from_secs(60)
    };
    let mut full = None;
    let mut seen = Instant::now();
    while event(None) {
        if let Some(write) = change.as_deref_mut() {
            write.check()?;
            if write.refresh() {
                refresh(&request, &mut packet)?;
                stream.write_all(&packet.split())?;
            }
        }
        if seen.elapsed().as_secs() > 100 {
            return Err("No fresh status".into());
        }
        if ping.elapsed().as_secs() > 18 {
            stream.write_all(&[192, 0])?;
            ping = Instant::now()
        }
        if full.is_some_and(|t: Instant| t.elapsed() >= refresh_period) {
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
                        if let Some(write) = change.as_deref_mut() {
                            if full.is_some() && !p.retain {
                                if let Some(payload) = write.on_report(&report, &d.model)? {
                                    Publish::new(
                                        &request,
                                        QoS::AtMostOnce,
                                        serde_json::to_vec(&payload)?,
                                    )
                                    .write(&mut packet)
                                    .map_err(|_| "Invalid filament request")?;
                                }
                                if write.confirmed() {
                                    return Ok(());
                                }
                            }
                        } else if report.is_object()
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

pub(super) fn local(mut d: Profile, s: &Value) -> std::result::Result<Profile, String> {
    if d.ip.is_empty() {
        d.ip = text(&s["localIp"])
    }
    if !cameras::private(&d.ip) && !(cfg!(test) && d.ip == "127.0.0.1" && d.mode == "LAN") {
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

pub(super) fn check_serial(tls: &native_tls::TlsStream<TcpStream>, d: &Profile) -> Result<()> {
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
    Ok(())
}

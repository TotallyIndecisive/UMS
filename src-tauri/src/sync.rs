use crate::database::{open, shared::*, Result};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const PORT: u16 = 49327;
const LIMIT: usize = 16 * 1024 * 1024;
struct Server {
    ip: Ipv4Addr,
    key: String,
    expires: Option<Instant>,
    pending: Option<String>,
}
static SERVER: Mutex<Option<Server>> = Mutex::new(None);
fn random() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}
fn timestamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}
fn address(s: &str) -> Result<Ipv4Addr> {
    let ip: Ipv4Addr = s.parse()?;
    if !(ip.is_private() || cfg!(test) && ip.is_loopback()) {
        return Err("Use a private IPv4 address on your Wi-Fi.".into());
    }
    Ok(ip)
}
fn frame(s: &mut TcpStream, b: &[u8]) -> Result<()> {
    s.write_all(&u16::try_from(b.len())?.to_be_bytes())?;
    s.write_all(b)?;
    Ok(())
}
fn read(s: &mut TcpStream, b: &mut [u8]) -> Result<usize> {
    let mut size = [0; 2];
    s.read_exact(&mut size)?;
    let n = u16::from_be_bytes(size) as usize;
    s.read_exact(&mut b[..n])?;
    Ok(n)
}
struct Channel(TcpStream, snow::TransportState);
impl Channel {
    fn connect(mut s: TcpStream, key: &str, client: bool) -> Result<Self> {
        s.set_nonblocking(false)?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.set_write_timeout(Some(Duration::from_secs(5)))?;
        let k = unhex(key)?;
        if k.len() != 32 {
            return Err("Invalid pairing code.".into());
        }
        let builder = snow::Builder::new("Noise_NNpsk0_25519_ChaChaPoly_SHA256".parse()?)
            .psk(0, k.as_slice().try_into()?)?;
        let mut h = if client {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut b = vec![0; 65535];
        for send in [client, !client] {
            if send {
                let n = h.write_message(&[], &mut b)?;
                frame(&mut s, &b[..n])?
            } else {
                let n = read(&mut s, &mut b)?;
                h.read_message(&b[..n], &mut [])?;
            }
        }
        Ok(Self(s, h.into_transport_mode()?))
    }
    fn send(&mut self, v: &Value) -> Result<()> {
        let bytes = serde_json::to_vec(v)?;
        if bytes.len() > LIMIT {
            return Err("Library exceeds 16 MiB.".into());
        }
        let mut b = vec![0; 65535];
        for block in bytes.chunks(60000).chain(std::iter::once(&[][..])) {
            let n = self.1.write_message(block, &mut b)?;
            frame(&mut self.0, &b[..n])?;
        }
        Ok(())
    }
    fn recv(&mut self) -> Result<Value> {
        let mut b = vec![0; 65535];
        let mut clear = vec![0; 65535];
        let mut all = vec![];
        loop {
            let n = read(&mut self.0, &mut b)?;
            let m = self.1.read_message(&b[..n], &mut clear)?;
            if m == 0 {
                break;
            }
            if all.len() + m > LIMIT {
                return Err("Sync limit exceeded.".into());
            }
            all.extend_from_slice(&clear[..m]);
        }
        Ok(serde_json::from_slice(&all)?)
    }
}
fn unhex(s: &str) -> Result<Vec<u8>> {
    if !s.is_ascii() || s.len() % 2 != 0 {
        return Err("Invalid pairing key.".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&s[i..i + 2], 16)?))
        .collect()
}
fn save_key(db: &Connection, s: &str) -> Result<()> {
    #[cfg(target_os = "android")]
    let s = crate::platform::android::profile(s.as_bytes().to_vec(), true)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    set(db, "secret", &s)
}
fn secret(db: &Connection) -> Result<String> {
    let key = get(db, "secret")?.ok_or("Pair again.")?;
    #[cfg(target_os = "android")]
    let key = String::from_utf8(crate::platform::android::profile(unhex(&key)?, false)?)?;
    Ok(key)
}
fn serve(sock: TcpStream, key: &str, dir: &Path) -> Result<()> {
    let mut c = Channel::connect(sock, key, false)?;
    let req = c.recv()?;
    let reply = {
        let mut lock = SERVER.lock().unwrap();
        let state = lock
            .as_mut()
            .filter(|v| v.key == key)
            .ok_or("Disconnected")?;
        if let Some(end) = state.expires {
            let next = req["pair"].as_str().ok_or("Pair first")?;
            if end <= Instant::now()
                || next.len() != 64
                || unhex(next)?.len() != 32
                || state.pending.as_deref().is_some_and(|k| k != next)
            {
                return Err("Invite unavailable".into());
            }
            state.pending = Some(next.into());
            json!({"waiting":true})
        } else {
            let mut db = open(dir)?;
            match exchange(&mut db, &req, dir) {
                Ok(v) => {
                    if v["conflicts"].is_null() {
                        set(&db, "last", &timestamp())?;
                    }
                    v
                }
                Err(e) => json!({"error":e.to_string()}),
            }
        }
    };
    c.send(&reply)
}
fn listen(dir: PathBuf, ip: Ipv4Addr, key: String, invite: bool) -> Result<()> {
    let mut lock = SERVER.lock().unwrap();
    if lock.as_ref().is_some_and(|s| s.ip == ip && s.key == key) {
        return Ok(());
    }
    let reuse = lock.as_ref().is_some_and(|s| s.ip == ip);
    if !reuse {
        let socket = TcpListener::bind((ip, PORT))?;
        socket.set_nonblocking(true)?;
        thread::spawn(move || loop {
            if !SERVER.lock().unwrap().as_ref().is_some_and(|s| s.ip == ip) {
                break;
            }
            match socket.accept() {
                Ok((s, peer)) if matches!(peer,SocketAddr::V4(a) if a.ip().is_private() || cfg!(test) && a.ip().is_loopback()) =>
                {
                    let key = SERVER
                        .lock()
                        .unwrap()
                        .as_ref()
                        .filter(|s| s.ip == ip)
                        .map(|s| s.key.clone());
                    if let Some(key) = key {
                        if let Err(_err) = serve(s, &key, &dir) {
                            #[cfg(test)]
                            eprintln!("Test sync error {_err}");
                        }
                    }
                }
                Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => break,
                _ => thread::sleep(Duration::from_millis(120)),
            }
        });
    }
    *lock = Some(Server {
        ip,
        key,
        expires: invite.then(|| Instant::now() + Duration::from_secs(300)),
        pending: None,
    });
    Ok(())
}
fn send(ip: Ipv4Addr, key: &str, req: &Value) -> Result<Value> {
    let s = TcpStream::connect_timeout(&(ip, PORT).into(), Duration::from_secs(3))
        .map_err(|_| "Mac offline. Check Wi-Fi, address and firewall.")?;
    let mut c = Channel::connect(s, key, true)
        .map_err(|_| "Check approval and pairing code on the Mac.")?;
    c.send(req)?;
    c.recv()
}
fn run(dir: PathBuf, op: &str, arg: Value, android: bool) -> Result<Value> {
    let mut db = open(&dir)?;
    let mut role = get(&db, "role")?.unwrap_or_default();
    if op == "disconnect" {
        if role == "joining" {
            db.execute_batch("BEGIN IMMEDIATE; UPDATE prints SET job=json_set(job,'$.review',json('true'),'$.status','pending') WHERE json_extract(job,'$.status')='queued'; DELETE FROM outbox; DELETE FROM sync_state; COMMIT;")?;
        }
        if db.query_row("SELECT COUNT(*) FROM outbox", [], |r| r.get::<_, i64>(0))? > 0 {
            return Err("Sync pending print reports before unpairing.".into());
        }
        if !android {
            *SERVER.lock().unwrap() = None;
        }
        db.execute("DELETE FROM sync_state", [])?;
        role.clear();
    }
    if op == "pause" {
        set(&db, "pause", if arg == true { "1" } else { "0" })?;
    }
    let paused = get(&db, "pause")?.as_deref() == Some("1");
    if paused && !android {
        *SERVER.lock().unwrap() = None;
    }
    if !android && !paused {
        if op == "invite" || role == "host" {
            let binding = (|| -> Result<()> {
                let ip = if cfg!(test) {
                    Ipv4Addr::LOCALHOST
                } else {
                    let socket = UdpSocket::bind("0.0.0.0:0")?;
                    socket.connect("192.0.2.1:9")?;
                    address(&socket.local_addr()?.ip().to_string())?
                };
                listen(
                    dir.clone(),
                    ip,
                    if role == "host" {
                        secret(&db)?
                    } else {
                        random()
                    },
                    role != "host",
                )
            })();
            if let Err(e) = binding {
                *SERVER.lock().unwrap() = None;
                if role == "host" {
                    return Ok(
                        json!({"role":role,"last":get(&db,"last")?,"warning":"Mac offline. Connect to private Wi-Fi to resume."}),
                    );
                }
                return Err(e);
            }
        }
        let mut lock = SERVER.lock().unwrap();
        if lock
            .as_ref()
            .and_then(|s| s.expires)
            .is_some_and(|end| end <= Instant::now())
        {
            *lock = None
        }
        if let Some(s) = lock.as_mut() {
            if op == "approve" {
                let key = s.pending.clone().ok_or("No pending request.")?;
                if arg != key[..6] {
                    return Err("Check the pairing number again.".into());
                }
                let tx = db.transaction()?;
                save_key(&tx, &key)?;
                set(&tx, "role", "host")?;
                tx.commit()?;
                role = "host".into();
                s.key = key;
                s.expires = None;
                s.pending = None;
            }
            return Ok(
                json!({"role":role,"ip":s.ip,"last":get(&db,"last")?,"invite":s.expires.map(|_|format!("ums1:{}:{}",s.ip,s.key)),"pending":s.pending.as_ref().map(|k|&k[..6])}),
            );
        }
    }
    if android && role.is_empty() && op == "join" {
        let code = arg["code"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .split(':')
            .collect::<Vec<_>>();
        if code.len() != 3 || code[0] != "ums1" {
            return Err("Scan the Mac pairing code.".into());
        }
        let ip = address(code[1])?;
        let key = random();
        let choice = arg["choice"]
            .as_str()
            .filter(|v| matches!(*v, "host" | "merge"))
            .ok_or("Choose how to pair.")?;
        let tx = db.transaction()?;
        save_key(&tx, &key)?;
        set(&tx, "ip", code[1])?;
        set(&tx, "choice", choice)?;
        set(&tx, "role", "joining")?;
        send(ip, code[2], &json!({"pair":key}))?;
        tx.commit()?;
        role = "joining".into();
    }
    if op == "address" && role == "client" {
        set(&db, "ip", &address(arg.as_str().unwrap_or(""))?.to_string())?;
    }
    let mut conflicts = Value::Null;
    if matches!(role.as_str(), "joining" | "client") && !paused && op == "sync" {
        let ip = address(&get(&db, "ip")?.unwrap_or_default())?;
        let tx = db.transaction()?;
        let mut req = request(&tx)?;
        tx.commit()?;
        req["choice"] = if role == "joining" && arg.is_null() {
            json!(get(&db, "choice")?)
        } else {
            arg
        };
        let response = send(ip, &secret(&db)?, &req)?;
        if let Some(msg) = response["error"].as_str() {
            return Err(msg.to_string().into());
        }
        conflicts = response["conflicts"].clone();
        if conflicts.is_null() {
            receive(&mut db, &req, &response, &dir)?;
            role = "client".into();
            set(&db, "last", &timestamp())?;
        }
    }
    let pending = if role == "client" {
        let req = request(&db)?;
        req["jobs"].as_array().unwrap().len() + req["patch"].as_object().unwrap().len()
    } else {
        0
    };
    Ok(
        json!({"role":role,"paused":paused,"ip":get(&db,"ip")?,"last":get(&db,"last")?,"count":pending,"conflicts":conflicts,"pending":if role=="joining"{Some(secret(&db)?[..6].to_string())}else{None}}),
    )
}
#[tauri::command]
pub async fn library_sync(
    app: tauri::AppHandle,
    op: String,
    arg: Value,
) -> std::result::Result<Value, String> {
    let dir = crate::location(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        run(dir, &op, arg, cfg!(target_os = "android")).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
fn encrypted_round_trip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let key = random();
    let other = key.clone();
    let task = thread::spawn(move || {
        let mut c = Channel::connect(listener.accept().unwrap().0, &other, false).unwrap();
        let data = c.recv().unwrap();
        c.send(&data).unwrap()
    });
    let mut c = Channel::connect(TcpStream::connect(addr).unwrap(), &key, true).unwrap();
    let data = json!({"sample":"x".repeat(130000)});
    c.send(&data).unwrap();
    assert_eq!(c.recv().unwrap(), data);
    task.join().unwrap()
}

#[test]
fn pair_approve_sync_revoke() -> Result<()> {
    let mac = tempfile::tempdir()?;
    let tablet = tempfile::tempdir()?;
    let host = |op: &str, arg: Value| run(mac.path().into(), op, arg, false);
    let client = |op: &str, arg: Value| run(tablet.path().into(), op, arg, true);
    let invite = host("invite", Value::Null)?;
    let pending = client("join", json!({"code":invite["invite"],"choice":"host"}))?;
    assert_eq!(pending["role"], "joining");
    assert!(host("approve", json!("wrong")).is_err());
    let status = host("status", Value::Null)?;
    assert_eq!(pending["pending"], status["pending"]);
    host("approve", pending["pending"].clone())?;
    assert_eq!(client("sync", Value::Null)?["role"], "client");
    let db = open(tablet.path())?;
    db.execute(
        "UPDATE settings SET prefs=json_set(prefs,'$.currency','EUR')",
        [],
    )?;
    client("sync", Value::Null)?;
    let db = open(mac.path())?;
    assert_eq!(
        db.query_row(
            "SELECT json_extract(prefs,'$.currency') FROM settings",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "EUR"
    );
    host("disconnect", Value::Null)?;
    assert!(client("sync", Value::Null).is_err());
    Ok(())
}

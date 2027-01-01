mod cameras;
mod filament;
pub(crate) mod jobs;
pub mod media;
mod motion;
mod report;
mod transport;
use crate::{database, database::Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn text(v: &Value) -> String {
    if v.is_number() {
        v.to_string()
    } else {
        v.as_str().unwrap_or("").to_owned()
    }
}
fn num(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    cameras: Vec<cameras::Camera>,
    serial: String,
    name: String,
    model: String,
    mode: String,
    #[serde(default)]
    ip: String,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    uid: String,
    #[serde(default)]
    china: bool,
}
impl Profile {
    fn validate(&self) -> Result<()> {
        if !(6..=32).contains(&self.serial.len())
            || !self.serial.bytes().all(|b| b.is_ascii_alphanumeric())
            || self.name.trim().is_empty()
            || !matches!(self.model.as_str(), "A1 mini" | "X2D")
        {
            return Err("Check the printer name, model and serial.".into());
        }
        if !self.ip.is_empty() && !cameras::private(&self.ip) {
            return Err("Use a private IPv4 address.".into());
        }
        if self.mode == "LAN" {
            if !self
                .ip
                .parse::<std::net::Ipv4Addr>()
                .is_ok_and(|ip| ip.is_private())
                || self.secret.len() != 8
            {
                return Err("Enter a private IPv4 address and 8-character LAN access code.".into());
            }
        } else if self.mode != "Cloud" || self.uid.is_empty() {
            return Err("Select a Bambu Cloud printer.".into());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Fleet(Mutex<Option<Vec<Worker>>>);
struct Worker {
    profile: Profile,
    alive: Arc<AtomicBool>,
    status: Arc<Mutex<Value>>,
    sync: Arc<Mutex<Value>>,
    motion: Arc<Mutex<Value>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release)
    }
}

fn resolve(dir: PathBuf, d: Profile, job: Value, alive: Arc<AtomicBool>) {
    if job["status"] != "pending"
        || job["review"] == true
        || job["mode"] != d.mode
        || job["feeds"] == json!({})
    {
        return;
    }
    thread::spawn(move || {
        for delay in [0, 15, 45, 120] {
            thread::sleep(Duration::from_secs(delay));
            if !alive.load(Ordering::Acquire) {
                return;
            }
            let lines = if d.mode == "Cloud" {
                transport::api(
                    &d.secret,
                    d.china,
                    &format!("user-service/my/tasks?deviceId={}&limit=15", d.serial),
                )
                .and_then(|v| jobs::cloud(&job, &v))
            } else {
                transport::slice(&d, &job).and_then(|xml| jobs::sliced(&job, &xml))
            };
            if let Some(lines) = lines {
                if alive.load(Ordering::Acquire) {
                    if let Ok(mut db) = database::open(&dir) {
                        let _ = jobs::settle(&mut db, &text(&job["id"]), &lines, false);
                    }
                }
                return;
            }
            if d.mode == "LAN" {
                break;
            }
        }
    });
}
fn start(dir: &Path, profile: Profile) -> Worker {
    let worker = Worker {
        profile: profile.clone(),
        motion: Arc::new(Mutex::new(Value::Null)),
        sync: Arc::new(Mutex::new(json!({}))),
        alive: Arc::new(AtomicBool::new(true)),
        status: Arc::new(Mutex::new(json!({"connection":"Connecting"}))),
    };
    if profile.mode == "Cloud" && profile.secret.is_empty() {
        *worker.status.lock().unwrap() = json!({"connection":"Signed out"});
        return worker;
    }
    let alive = worker.alive.clone();
    let status = worker.status.clone();
    let dir = dir.to_owned();
    thread::spawn(move || {
        let mut wait = 3;
        if let Ok(list) = database::open(&dir).and_then(|db| jobs::history(&db)) {
            for j in list {
                if j["serial"] == profile.serial
                    && now().saturating_sub(num(&j["ended"]).unwrap_or(0)) < 600000
                {
                    resolve(dir.clone(), profile.clone(), j, alive.clone())
                }
            }
        }
        while alive.load(Ordering::Acquire) {
            let connection_id = uuid::Uuid::new_v4().to_string();
            let mut last = Value::Null;
            let result = transport::listen(&profile, |p| {
                if !alive.load(Ordering::Acquire) {
                    return false;
                }
                let Some(p) = p else { return true };
                wait = 3;
                let s = {
                    let mut live = status.lock().unwrap();
                    if live["connectionId"] != connection_id {
                        *live = json!({"connectionId":connection_id});
                    }
                    report::merge(&mut live, &p);
                    live["seen"] = json!(now());
                    live["connection"] = json!("Online");
                    live.clone()
                };
                let key = json!([
                    s["state"],
                    s["start"],
                    s["lan"],
                    s["task"],
                    s["mapping"],
                    s["file"],
                    s["title"],
                    s["units"],
                    s["plate"]
                ]);
                if key != last {
                    match database::open(&dir)
                        .and_then(|mut db| jobs::observe(&mut db, &profile, &s))
                    {
                        Ok(job) => {
                            last = key;
                            if let Some(job) = job {
                                resolve(dir.clone(), profile.clone(), job, alive.clone())
                            }
                        }
                        Err(_) => {
                            status.lock().unwrap()["warning"] =
                                json!("Could not record this print. Check library access.")
                        }
                    }
                }

                true
            });
            let reason = result.err().map(|e| e.to_string()).unwrap_or_default();
            let message = match reason.as_str() {
                "Sign-in rejected" | "Subscription rejected" => "Check credentials",
                "No fresh status" => "Awaiting report",
                _ => "Offline · retrying",
            };
            *status.lock().unwrap() = json!({"connection":message});
            thread::sleep(Duration::from_secs(wait));
            wait = (wait * 2).min(60);
        }
    });
    worker
}
fn store(dir: &Path, profiles: &[Profile]) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let data = serde_json::to_vec(profiles)?;
    #[cfg(target_os = "android")]
    let data = crate::platform::android::profile(data, true)?;
    file.write_all(&data)?;
    file.as_file().sync_all()?;
    file.persist(dir.join("printer-profiles.json"))?;
    Ok(())
}
fn command(dir: &Path, fleet: &Fleet, op: &str, arg: Value) -> Result<Value> {
    if op == "discover" {
        let token = text(&arg["token"]);
        let china = arg["china"] == true;
        let data = transport::api(&token, china, "iot-service/api/user/bind")
            .ok_or("Check the access token, region and internet connection.")?;
        return Ok(Value::Array(array(&data["devices"]).iter().map(|v|json!({"serial":v["dev_id"],"name":v["name"],"model":v["dev_product_name"],"online":v["online"]})).collect()));
    }
    let mut candidate = None;
    if op == "add" {
        let mut d: Profile = serde_json::from_value(arg.clone())?;
        if d.mode == "Cloud" {
            let list = transport::api(&d.secret, d.china, "iot-service/api/user/bind")
                .ok_or("Account unavailable.")?;
            if !array(&list["devices"])
                .iter()
                .any(|p| p["dev_id"] == d.serial)
            {
                return Err("Select a printer linked to this account.".into());
            }
            let info = transport::api(&d.secret, d.china, "design-user-service/my/preference")
                .ok_or("Cloud sign-in failed. Check your token.")?;
            d.uid = text(&info["uid"]);
        }
        d.validate()?;
        candidate = Some(d)
    }
    let mut db = database::open(dir)?;
    let mut guard = fleet.0.lock().unwrap();
    if guard.is_none() {
        let path = dir.join("printer-profiles.json");
        let profiles: Vec<Profile> = if path.exists() {
            let data = fs::read(path)?;
            #[cfg(target_os = "android")]
            let data = crate::platform::android::profile(data, false)?;
            serde_json::from_slice(&data)?
        } else {
            vec![]
        };
        for d in &profiles {
            d.validate()?
        }
        *guard = Some(profiles.into_iter().map(|d| start(dir, d)).collect())
    }
    let workers = guard.as_mut().unwrap();
    let serial = text(&arg["serial"]);
    if op == "add" && arg["editing"] != true && workers.iter().any(|w| w.profile.serial == serial) {
        return Err("Already added. Use Connection settings to edit this printer.".into());
    }
    if matches!(op, "link" | "move" | "add" | "remove" | "logout")
        && workers
            .iter()
            .any(|w| w.profile.serial == serial && w.motion.lock().unwrap()["state"] == "pending")
    {
        return Err("Wait for the current filament change to finish.".into());
    }
    match op {
        "move" => {
            let worker = workers
                .iter()
                .find(|w| w.profile.serial == serial)
                .ok_or("Select a printer.")?;
            motion::start_change(dir, worker, &arg)?;
        }
        "camera" | "forget" => cameras::update(dir, workers, &serial, arg, op == "forget")?,
        "logout" => {
            let index = workers
                .iter()
                .position(|w| w.profile.serial == serial && w.profile.mode == "Cloud")
                .ok_or("Choose a Cloud printer.")?;
            let mut profiles: Vec<_> = workers.iter().map(|w| w.profile.clone()).collect();
            profiles[index].secret.clear();
            store(dir, &profiles)?;
            workers[index] = start(dir, profiles[index].clone());
        }
        "add" | "remove" => {
            let mut profiles: Vec<_> = workers
                .iter()
                .filter(|w| w.profile.serial != serial)
                .map(|w| w.profile.clone())
                .collect();
            if let Some(d) = candidate.as_mut() {
                d.cameras = workers
                    .iter()
                    .find(|w| {
                        w.profile.serial == serial
                            && (cfg!(target_os = "android") || d.model == "A1 mini")
                    })
                    .map(|w| w.profile.cameras.clone())
                    .unwrap_or_default();
            }
            if let Some(d) = candidate.as_ref() {
                profiles.push(d.clone())
            }
            store(dir, &profiles)?;
            workers.retain(|w| w.profile.serial != serial);
            if let Some(d) = candidate {
                workers.push(start(dir, d))
            } else {
                db.execute("DELETE FROM feeds WHERE serial=?1", [&serial])?;
                db.execute("DELETE FROM active_jobs WHERE serial=?1", [&serial])?;
            }
        }
        "link" => {
            let slot = text(&arg["slot"]);
            let spool = text(&arg["spool"]);
            let worker = workers
                .iter()
                .find(|w| w.profile.serial == serial)
                .ok_or("Select a printer.")?;
            let target = filament::target(&worker.profile.model, &slot);
            if target.is_none() && filament::ams_index(&slot).is_none() {
                return Err("Unknown printer feed.".into());
            }
            if worker
                .sync
                .lock()
                .unwrap()
                .as_object()
                .unwrap()
                .values()
                .any(|v| v["state"] == "pending")
            {
                return Err("Wait for the printer update to finish.".into());
            }
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut change = None;
            if !spool.is_empty() {
                let raw: String =
                    tx.query_row("SELECT details FROM spools WHERE id=?1", [&spool], |r| {
                        r.get(0)
                    })?;
                let details: Value = serde_json::from_str(&raw)?;
                if details["archived"] == true {
                    return Err("Restore the spool before linking it.".into());
                }
                if let Some(id) = target.filter(|_| arg["sync"] == true) {
                    change = Some((id, details))
                }
            }
            let same = jobs::feeds(&tx, &serial)?[&slot] == spool;
            if !same {
                tx.execute(
                    "DELETE FROM feeds WHERE serial=?1 AND slot=?2",
                    [&serial, &slot],
                )?;
                if !spool.is_empty() {
                    tx.execute(
                        "INSERT INTO feeds VALUES(?1,?2,?3)",
                        [&serial, &slot, &spool],
                    )
                    .map_err(|_| "Spool already assigned. Unlink it first.")?;
                }
                tx.execute(
                    "UPDATE active_jobs SET job=json_set(job,'$.review',json('true')) WHERE serial=?1",
                    [&serial],
                )?;
            }
            tx.commit()?;
            if let Some((destination, details)) = change {
                filament::schedule(dir, worker, slot, destination, details)
            } else {
                worker
                    .sync
                    .lock()
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .remove(&slot);
            }
        }
        "manual" => {
            let lines: Vec<(String, i64)> = serde_json::from_value(arg["lines"].clone())?;
            jobs::settle(&mut db, &text(&arg["id"]), &lines, true)?;
        }
        "list" => (),
        _ => return Err("Unknown device action".into()),
    }
    let mut devices = vec![];
    for w in workers.iter() {
        let d = &w.profile;
        let status = w.status.lock().unwrap().clone();
        let feeds = jobs::feeds(&db, &d.serial)?;
        let controls = motion::controls(d, &status, &feeds);
        devices.push(json!({"controls":controls,"motion":*w.motion.lock().unwrap(),"serial":d.serial,"name":d.name,"mode":d.mode,"model":d.model,"ip":d.ip,"cameras":cameras::list(d),"china":d.china,"status":status,"sync":*w.sync.lock().unwrap(),"feeds":feeds}));
    }
    let revision: i64 = db.query_row("SELECT revision FROM settings", [], |r| r.get(0))?;
    Ok(json!({"devices":devices,"history":jobs::history(&db)?,"revision":revision}))
}
#[tauri::command]
pub async fn printers(
    app: tauri::AppHandle,
    op: String,
    arg: Value,
) -> std::result::Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::location(&app)?;
        command(&dir, &app.state::<Fleet>(), &op, arg).map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "Device worker stopped".to_string())?
}
#[cfg(test)]
mod tests;

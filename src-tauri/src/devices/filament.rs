// One explicit selection, one local settings command. Never replay after reconnect.
use super::*;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    External(u64),
    Ams { unit: u64, slot: u64 },
}

pub(super) fn ams_index(key: &str) -> Option<u64> {
    let index = key.strip_prefix('a')?.parse::<u64>().ok()?;
    (index < 16 && key == format!("a{index}")).then_some(index)
}
pub(super) fn target(model: &str, key: &str) -> Option<Target> {
    match key {
        "ext" => Some(Target::External(255)),
        "ext2" if model == "X2D" => Some(Target::External(254)),
        _ if model == "X2D" => {
            let index = ams_index(key)?;
            Some(Target::Ams {
                unit: index / 4,
                slot: index % 4,
            })
        }
        _ => None,
    }
}
impl Target {
    fn tray(self, p: &Value) -> Option<&Value> {
        match self {
            Self::External(unit) => array(&p["vir_slot"])
                .iter()
                .find(|t| num(&t["id"]) == Some(unit))
                .or_else(|| (unit == 255 && p["vt_tray"].is_object()).then_some(&p["vt_tray"])),
            Self::Ams { unit, slot } => {
                let ams = array(&p["ams"]["ams"])
                    .iter()
                    .find(|a| num(&a["id"]) == Some(unit))?;
                array(&ams["tray"])
                    .iter()
                    .find(|t| num(&t["id"]) == Some(slot))
            }
        }
    }
    fn matches_reply(self, p: &Value) -> bool {
        let (unit, slot, tray) = self.address();
        [("ams_id", unit), ("slot_id", slot), ("tray_id", tray)]
            .iter()
            .all(|(key, want)| p[*key].is_null() || num(&p[*key]) == Some(*want))
    }
    fn address(self) -> (u64, u64, u64) {
        match self {
            Self::External(id) => (id, 0, 254),
            Self::Ams { unit, slot } => (unit, slot, slot),
        }
    }
}
fn settings(spool: &Value, target: Target) -> Result<Value> {
    let (unit, slot, tray) = target.address();
    let material = text(&spool["material"]).trim().to_ascii_uppercase();
    let (kind, generic) = match material.as_str() {
        "PLA" | "PLA BASIC" | "PLA MATTE" | "PLA SILK" | "PLA MARBLE" | "PLA GLOW" => {
            ("PLA", "GFL99")
        }
        "PLA-CF" => ("PLA-CF", "GFL98"),
        "PETG" | "PETG BASIC" | "PETG MATTE" => ("PETG", "GFG99"),
        "ABS" | "ABS BASIC" => ("ABS", "GFB99"),
        "ASA" => ("ASA", "GFB98"),
        "TPU" | "TPU 90A" => ("TPU", "GFU99"),
        "PA" => ("PA", "GFN99"),
        "PC" => ("PC", "GFC99"),
        "PVA" => ("PVA", "GFS99"),
        _ => return Err("No matching printer preset for this material.".into()),
    };
    let preset = if spool["brand"] == "Bambu Lab" {
        match material.as_str() {
            "PLA BASIC" => "GFA00",
            "PLA MATTE" => "GFA01",
            "ABS BASIC" => "GFB00",
            "ASA" => "GFB01",
            "PC" => "GFC00",
            _ => generic,
        }
    } else {
        generic
    };
    let color = text(&spool["color"])
        .trim_start_matches('#')
        .to_ascii_uppercase();
    let min = num(&spool["temps"][0]).unwrap_or_default();
    let max = num(&spool["temps"][1]).unwrap_or_default();
    if color.len() != 6
        || !color.bytes().all(|b| b.is_ascii_hexdigit())
        || min == 0
        || min > max
        || max > 350
    {
        return Err("Check the spool colour and nozzle temperature range.".into());
    }
    Ok(json!({
        "command":"ams_filament_setting",
        "sequence_id":(now()%1_000_000_000).to_string(),
        "ams_id":unit,"tray_id":tray,"slot_id":slot,
        "tray_info_idx":preset,"tray_type":kind,
        "tray_color":format!("{color}FF"),
        "nozzle_temp_min":min,"nozzle_temp_max":max
    }))
}
pub(super) fn idle(s: &Value) -> bool {
    matches!(
        s["state"].as_str(),
        Some("IDLE" | "FINISH" | "FAILED" | "CANCELLED")
    )
}

pub(super) struct Change {
    target: Target,
    command: Value,
    sent: bool,
    pub confirmed: bool,
    refreshed: bool,
    started: Instant,
    status: Value,
    alive: Arc<AtomicBool>,
    blocked: Option<&'static str>,
    assignment: Option<(PathBuf, String, String, Value)>,
}
impl Change {
    pub fn new(spool: &Value, target: Target, alive: Arc<AtomicBool>) -> Result<Self> {
        Ok(Self {
            target,
            command: settings(spool, target)?,
            sent: false,
            confirmed: false,
            refreshed: false,
            started: Instant::now(),
            status: json!({}),
            alive,
            blocked: None,
            assignment: None,
        })
    }
    fn block<T>(&mut self, message: &'static str) -> Result<T> {
        self.blocked = Some(message);
        Err(message.into())
    }
    // The user may edit, archive or replace the spool during the Cloud lookup.
    fn still_loaded(&self) -> bool {
        let Some((dir, serial, slot, expected)) = &self.assignment else {
            return true;
        };
        let Ok(db) = database::open(dir) else {
            return false;
        };
        let row:rusqlite::Result<String>=db.query_row(
            "SELECT s.details FROM spools s JOIN feeds f ON f.spool=s.id WHERE f.serial=?1 AND f.slot=?2",
            [serial,slot],|r|r.get(0));
        row.ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .as_ref()
            == Some(expected)
    }
}
impl transport::LocalWrite for Change {
    fn confirmed(&self) -> bool {
        self.confirmed
    }
    fn check(&self) -> Result<()> {
        if !self.alive.load(Ordering::Acquire) {
            return Err("Printer connection changed.".into());
        }
        if self.started.elapsed() >= Duration::from_secs(12) {
            return Err("Timed out waiting for printer status.".into());
        }
        Ok(())
    }
    fn refresh(&mut self) -> bool {
        if self.sent && !self.refreshed && self.started.elapsed() >= Duration::from_secs(2) {
            self.refreshed = true;
            true
        } else {
            false
        }
    }
    fn on_report(&mut self, p: &Value, model: &str) -> Result<Option<Value>> {
        self.check()?;
        if p["command"] == "ams_filament_setting" {
            if self.sent
                && self.target.matches_reply(p)
                && text(&p["sequence_id"]) == self.command["sequence_id"]
            {
                match text(&p["result"]).to_ascii_lowercase().as_str() {
                    "success" => self.confirmed = true,
                    "" => (),
                    _ => return self.block("Printer rejected the change. Check LAN control permissions and Developer Mode."),
                }
            }
            return Ok(None);
        }
        if p["command"] != "push_status" && !p["gcode_state"].is_string() {
            return Ok(None);
        }
        let tray = self.target.tray(p);
        if self.sent {
            self.confirmed = tray.is_some_and(|t| {
                ["tray_type", "tray_color", "tray_info_idx"]
                    .iter()
                    .all(|k| text(&t[k]).eq_ignore_ascii_case(&text(&self.command[k])))
                    && ["nozzle_temp_min", "nozzle_temp_max"]
                        .iter()
                        .all(|k| num(&t[k]) == num(&self.command[k]))
            });
            return Ok(None);
        }
        report::merge(&mut self.status, p);
        if self.status["state"].is_null() {
            return Ok(None);
        }
        if !idle(&self.status) {
            return self.block("Wait until the printer is idle.");
        }
        if model == "A1 mini" && self.status["filamentPresent"] == false {
            return self
                .block("The filament sensor reports an empty toolhead. Finish loading first.");
        }
        match self.target {
            Target::External(254) if self.status["external2"] != true => return Ok(None),
            Target::Ams { unit, slot } => {
                let index = unit * 4 + slot;
                let key = format!("a{index}");
                let info = &self.status["trays"][&key];
                if !self.status["units"].is_null()
                    && num(&self.status["units"]).unwrap_or_default() & (1 << unit) == 0
                {
                    return self
                        .block("Selected AMS is disconnected. Check the unit before retrying.");
                }
                let model = &self.status["models"][unit.to_string()];
                if model.is_string() && model != "AMS 2 Pro" {
                    return self.block("Printer updates require an AMS 2 Pro in this position.");
                }
                if info["empty"] == true {
                    return self.block("This AMS slot is empty. Load the spool, then retry.");
                }
                if info["reading"] == true {
                    return self.block("The AMS is reading this slot. Retry when it finishes.");
                }
                if info["rfid"] == true {
                    return self.block("The AMS manages this RFID spool automatically.");
                }
                // A presence bit alone cannot identify an editable tray.
                if model != "AMS 2 Pro"
                    || info["reported"] != true
                    || (info["empty"] != false && text(&info["material"]).is_empty())
                {
                    return Ok(None);
                }
            }
            _ => (),
        }
        if !self.still_loaded() {
            return self.block("Spool details changed. Select the loaded spool again.");
        }
        self.check()?;
        self.sent = true;
        self.started = Instant::now();
        Ok(Some(json!({"print":self.command})))
    }
}

pub(super) fn update(w: &WorkerSnapshot, slot: &str, target: Target, spool: Value) -> Result<()> {
    let d = w.profile.clone();
    let s = w.status.lock().unwrap().clone();
    if s["connection"] != "Online" {
        return Err("Printer offline. Reconnect and retry.".into());
    }
    if !idle(&s) {
        return Err("Wait until the printer is idle, then retry.".into());
    }
    if d.model == "A1 mini" && s["filamentPresent"] == false {
        return Err("Finish loading filament before retrying.".into());
    }
    let mut local = transport::local(d, &s)?;
    local.mode = "LAN".into();
    let mut change = Change::new(&spool, target, w.alive.clone())?;
    change.assignment = Some((w.dir.clone(), local.serial.clone(), slot.into(), spool));
    let _ = transport::session(&local, |_| true, Some(&mut change));
    if change.confirmed {
        return Ok(());
    }
    if let Some(reason) = change.blocked {
        return Err(reason.into());
    }
    if !change.sent && matches!(target, Target::Ams { .. }) && change.status["state"].is_string() {
        return Err(
            "Could not verify this AMS 2 Pro slot. Check the loaded spool and retry.".into(),
        );
    }
    if change.sent {
        return Err("No confirmation. Check the printer screen before retrying.".into());
    }
    Err("Local control unavailable. Check Wi-Fi, LAN access and Developer Mode, then retry.".into())
}

pub(super) struct WorkerSnapshot {
    pub(super) profile: Profile,
    pub(super) status: Arc<Mutex<Value>>,
    pub(super) alive: Arc<AtomicBool>,
    pub(super) dir: PathBuf,
}
pub(super) fn schedule(dir: &Path, w: &Worker, slot: String, target: Target, spool: Value) {
    let snapshot = WorkerSnapshot {
        profile: w.profile.clone(),
        status: w.status.clone(),
        alive: w.alive.clone(),
        dir: dir.to_owned(),
    };
    let results = w.sync.clone();
    results.lock().unwrap()[&slot] = json!({"state":"pending","message":"Updating printer…"});
    thread::spawn(move || {
        let outcome = match update(&snapshot, &slot, target, spool) {
            Ok(()) => {
                json!({"state":"confirmed","message":"Printer confirmed the filament settings."})
            }
            Err(e) => json!({"state":"unconfirmed","message":format!("Saved in UMS. {e}")}),
        };
        results.lock().unwrap()[&slot] = outcome;
    });
}

#[cfg(test)]
mod tests {
    use super::transport::LocalWrite;
    use super::*;
    fn fixture() -> Change {
        Change::new(&json!({"brand":"Bambu Lab","material":"PLA Matte","color":"#1122aa","temps":[190,240,45,65]}),Target::External(255),Arc::new(AtomicBool::new(true))).unwrap()
    }
    #[test]
    fn gates_and_protocol() {
        for state in ["PAUSE", "RUNNING", "SLICING", "PREPARE", "UNKNOWN"] {
            let mut change = fixture();
            assert!(change
                .on_report(&json!({"gcode_state":state}), "A1 mini")
                .is_err());
            assert!(!change.sent)
        }
        let mut change = fixture();
        assert!(change
            .on_report(&json!({"command":"push_status","bed_temper":22}), "A1 mini")
            .unwrap()
            .is_none());
        assert!(change
            .on_report(
                &json!({"gcode_state":"IDLE","hw_switch_state":0}),
                "A1 mini"
            )
            .is_err());
        assert!(!change.sent);
        let mut change = fixture();
        let sent = change
            .on_report(
                &json!({"gcode_state":"FINISH","hw_switch_state":1}),
                "A1 mini",
            )
            .unwrap()
            .unwrap();
        assert_eq!(sent["print"]["tray_info_idx"], "GFA01");
        assert_eq!(sent["print"]["tray_color"], "1122AAFF");
        assert!(change
            .on_report(&json!({"gcode_state":"IDLE"}), "A1 mini")
            .unwrap()
            .is_none());
        change
            .on_report(
                &json!({"command":"ams_filament_setting","result":"success","sequence_id":"wrong"}),
                "A1 mini",
            )
            .unwrap();
        assert!(!change.confirmed);
        assert!(change.on_report(&json!({"command":"ams_filament_setting","result":"fail","sequence_id":sent["print"]["sequence_id"]}),"A1 mini").is_err());
        assert!(!change.confirmed);
    }
    fn ams_change() -> Change {
        Change::new(
            &json!({"brand":"Generic","material":"PETG Basic","color":"#ef1234","temps":[230,255]}),
            target("X2D", "a6").unwrap(),
            Arc::new(AtomicBool::new(true)),
        )
        .unwrap()
    }
    fn ams_status() -> Value {
        json!({"command":"push_status","gcode_state":"IDLE","ams":{
            "ams_exist_bits":"2","tray_exist_bits":"40",
            "ams":[{"id":"1","info":"03","tray":[{"id":"2","tag_uid":"00000000"}]}]}})
    }
    #[test]
    fn ams_requires_a_loaded_editable_slot() {
        for (path, value) in [
            ("/ams/ams_exist_bits", json!("1")),
            ("/ams/ams/0/info", json!("01")),
            ("/ams/tray_exist_bits", json!("00")),
            ("/ams/ams/0/tray/0/tag_uid", json!("0000ABCD")),
            ("/gcode_state", json!("PAUSE")),
        ] {
            let mut c = ams_change();
            let mut report = ams_status();
            *report.pointer_mut(path).unwrap() = value;
            assert!(c.on_report(&report, "X2D").is_err(), "{path}");
            assert!(!c.sent)
        }
        let mut c = ams_change();
        let mut report = ams_status();
        report["ams"]["tray_reading_bits"] = json!("40");
        assert!(c.on_report(&report, "X2D").is_err());
        assert!(!c.sent);
    }
    #[test]
    fn ams_uses_only_the_selected_tray() {
        let mut c = ams_change();
        let mut partial = ams_status();
        partial["ams"]["ams"][0]["tray"] = json!([]);
        assert!(c.on_report(&partial, "X2D").unwrap().is_none());
        let sent = c
            .on_report(
                &json!({"command":"push_status","ams":{"ams":[{"id":1,"tray":[{"id":"2"}]}]}}),
                "X2D",
            )
            .unwrap()
            .unwrap();
        let cmd = &sent["print"];
        assert_eq!(cmd["ams_id"], 1);
        assert_eq!(cmd["tray_id"], 2);
        assert_eq!(cmd["slot_id"], 2);
        let mut ack = json!({"command":"ams_filament_setting","sequence_id":cmd["sequence_id"],"ams_id":0,"slot_id":2,"result":"success"});
        c.on_report(&ack, "X2D").unwrap();
        assert!(!c.confirmed);
        let mut tray = cmd.clone();
        tray["id"] = json!(1);
        c.on_report(
            &json!({"command":"push_status","ams":{"ams":[{"id":1,"tray":[tray]}]}}),
            "X2D",
        )
        .unwrap();
        assert!(!c.confirmed);
        ack["ams_id"] = json!(1);
        c.on_report(&ack, "X2D").unwrap();
        assert!(c.confirmed);
    }
    #[test]
    fn no_guessing() {
        assert_eq!(target("A1 mini", "ext2"), None);
        assert_eq!(target("X2D", "ext2"), Some(Target::External(254)));
        assert_eq!(target("A1 mini", "a0"), None);
        assert!(settings(
            &json!({"material":"Unknown","color":"#aaaaaa","temps":[200,230]}),
            Target::External(255)
        )
        .is_err());
        let mut c = fixture();
        c.target = Target::External(254);
        assert!(c
            .on_report(
                &json!({"gcode_state":"IDLE","vir_slot":[{"id":255}]}),
                "X2D"
            )
            .unwrap()
            .is_none());
        assert!(!c.sent);
        c.alive.store(false, Ordering::Release);
        assert!(c
            .on_report(
                &json!({"gcode_state":"IDLE","vir_slot":[{"id":254}]}),
                "X2D"
            )
            .is_err());
        assert!(!c.sent);
    }
}

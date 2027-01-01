// Physical filament changes are distinct from editing a library assignment.
// A foreground request can be manual or a single timed follow-up to a confirmed unload.
use super::*;
use filament::{Target, WorkerSnapshot};
use std::time::Instant;
use transport::LocalWrite;

const HEADS: [&str; 2] = ["right", "left"];
fn destinations(model: &str) -> &'static [&'static str] {
    match model {
        "A1 mini" => &["nozzle"],
        "X2D" => &HEADS,
        _ => &[],
    }
}
fn ready(s: &Value) -> bool {
    filament::idle(s) && s["amsBusy"] != true && num(&s["printError"]).unwrap_or(0) == 0
}
fn online(s: &Value) -> bool {
    s["connection"] == "Online" && now().saturating_sub(num(&s["seen"]).unwrap_or(0)) < 75000
}
// On a standalone A1 mini, tray_now can keep the old route during cooldown.
fn external_sensor(s: &Value) -> Option<bool> {
    if num(&s["units"]).unwrap_or_default() != 0 || matches!(num(&s["trayNow"]), Some(0..=253)) {
        return None;
    }
    s["filamentPresent"].as_bool()
}
fn position(s: &Value, head: &str) -> Option<String> {
    if head == "nozzle" {
        if let Some(present) = external_sensor(s) {
            return Some(if present { "ext".into() } else { String::new() });
        }
        return match (s["filamentPresent"].as_bool(), num(&s["trayNow"])) {
            (Some(false), None | Some(255)) | (None, Some(255)) => Some(String::new()),
            (Some(true), None) if num(&s["units"]).unwrap_or(0) == 0 => Some("ext".into()),
            (Some(true) | None, Some(254)) => Some("ext".into()),
            _ => None,
        };
    }
    if s[head]["empty"] == true {
        Some(String::new())
    } else {
        s[head]["slot"].as_str().map(str::to_owned)
    }
}
fn options(model: &str, s: &Value, slot: &str, assigned: bool) -> Value {
    let Some(target) = filament::target(model, slot) else {
        return Value::Null;
    };
    let heads = destinations(model);
    if heads.is_empty() {
        return Value::Null;
    }
    let unavailable = |why: &str| json!({"load":[],"reason":why});
    if !ready(s) {
        return unavailable("Wait for an idle printer.");
    }
    match target {
        Target::External(254) if s["external2"] != true => {
            return unavailable("External feed not detected.")
        }
        Target::Ams { unit, .. } => {
            if s["models"][unit.to_string()] != "AMS 2 Pro"
                || num(&s["units"]).unwrap_or(0) & (1 << unit) == 0
            {
                return Value::Null;
            }
            let tray = &s["trays"][slot];
            if tray["reading"] == true
                || tray["empty"] == true
                || tray["reported"] != true
                || (tray["empty"] != false && text(&tray["material"]).is_empty())
            {
                return unavailable("Check the spool in this AMS slot.");
            }
        }
        _ => (),
    }
    let mut empty = vec![];
    let mut loaded = vec![];
    for &head in heads {
        match position(s, head) {
            Some(v) if v == slot => loaded.push(head),
            Some(v) if v.is_empty() => empty.push(head),
            None => return unavailable("Waiting for filament sensors."),
            _ => (),
        }
    }
    if loaded.len() == 1 {
        return json!({"load":[],"unload":loaded[0]});
    }
    if model == "A1 mini" && slot == "ext" && external_sensor(s) == Some(false) {
        return json!({"load":["nozzle"],"empty":true});
    }
    if assigned {
        return unavailable("Assigned in UMS. Check the feed and unlink if empty.");
    }
    if !loaded.is_empty() || empty.is_empty() {
        return unavailable("Unload the occupied nozzle first.");
    }
    json!({"load":empty})
}
pub(super) fn controls(d: &Profile, s: &Value, feeds: &Value) -> Value {
    if d.mode != "LAN" || destinations(&d.model).is_empty() {
        return Value::Null;
    }
    let mut out = json!({});
    for slot in ["ext".into(), "ext2".into()]
        .into_iter()
        .chain((0..16).map(|i| format!("a{i}")))
    {
        if filament::target(&d.model, &slot).is_none() {
            continue;
        }
        let mut choice = options(&d.model, s, &slot, feeds[&slot].is_string());
        if !choice.is_null() && !online(s) {
            choice = json!({"load":[],"reason":"Waiting for a live LAN connection."})
        }
        if !choice.is_null() {
            out[slot] = choice
        }
    }
    out
}

struct Move {
    w: WorkerSnapshot,
    slot: String,
    head: String,
    load: bool,
    spool: Value,
    previous: Value,
    automatic: bool,
    status: Value,
    sent: bool,
    confirmed: bool,
    seq: String,
    start: Instant,
    refresh_at: Instant,
    observed: Option<Instant>,
}
impl Move {
    fn valid(&self, s: &Value) -> bool {
        if self.automatic && self.head == "nozzle" && s["filamentPresent"] != false {
            return false;
        }
        let choices = options(
            &self.w.profile.model,
            s,
            &self.slot,
            self.previous.is_string(),
        );
        if self.load {
            array(&choices["load"]).iter().any(|h| h == &self.head)
        } else {
            choices["unload"] == self.head
        }
    }
    fn verify(&self, db: &rusqlite::Connection) -> Result<()> {
        let linked = jobs::feeds(db, &self.w.profile.serial)?;
        let id = text(&self.spool["id"]);
        if (self.load && linked[&self.slot] != self.previous)
            || (!self.load && text(&linked[&self.slot]) != id)
        {
            return Err("Assignment changed. Check the printer and library.".into());
        }
        if !id.is_empty() {
            let current = details(db, &id)?;
            if current != self.spool {
                return Err("Spool details changed. Check the library.".into());
            }
            if self.load
                && self.previous != id
                && db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM feeds WHERE spool=?)",
                    [&id],
                    |r| r.get::<_, bool>(0),
                )?
            {
                return Err("This spool is already assigned.".into());
            }
        }
        Ok(())
    }
    fn payload(&self) -> Result<Value> {
        let target = filament::target(&self.w.profile.model, &self.slot).ok_or("Unknown feed.")?;
        let (unit, slot, index) = match target {
            Target::External(id) => (id, 0, id),
            Target::Ams { unit, slot } => (unit, slot, unit * 4 + slot),
        };
        let temp = if self.load {
            let min = num(&self.spool["temps"][0]).unwrap_or(0);
            let max = num(&self.spool["temps"][1]).unwrap_or(0);
            if min < 150 || min > max || max > 300 {
                return Err(
                    "Check the spool nozzle range. Use the printer for ranges outside 150–300 °C."
                        .into(),
                );
            }
            ((min + max) / 2) as i64
        } else {
            210
        }; // Bambu Studio default for unload requests.
        let mut cmd = json!({"command":"ams_change_filament","sequence_id":self.seq,"ams_id":unit,"slot_id":if self.load{slot}else{255},"target":if self.load{index}else{255},"curr_temp":temp,"tar_temp":temp});
        if let Some(i) = HEADS.iter().position(|&h| h == self.head) {
            cmd["extruder_id"] = json!(i)
        }
        Ok(json!({"print":cmd}))
    }
    fn finish(&self) -> Result<()> {
        let mut db = database::open(&self.w.dir)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        self.verify(&tx)?;
        let serial = &self.w.profile.serial;
        if self.load {
            tx.execute(
                "INSERT INTO feeds VALUES(?,?,?) ON CONFLICT(serial,slot) DO UPDATE SET spool=excluded.spool",
                rusqlite::params![serial, self.slot, self.spool["id"].as_str()],
            )?;
        } else {
            tx.execute(
                "DELETE FROM feeds WHERE serial=? AND slot=?",
                [serial, &self.slot],
            )?;
        }
        tx.execute(
            "UPDATE active_jobs SET job=json_set(job,'$.review',json('true')) WHERE serial=?",
            [serial],
        )?;
        tx.commit()?;
        Ok(())
    }
    fn run(&mut self) -> Result<()> {
        let d = self.w.profile.clone();
        transport::session(&d, |_| true, Some(self))?;
        if !self.confirmed {
            return Err("Connection ended before sensor confirmation.".into());
        }
        // The write socket can receive the sensor edge before the monitor.
        // Update only the feed fields so unrelated telemetry stays intact.
        if self.head == "nozzle" {
            let mut live = self.w.status.lock().unwrap();
            if online(&live) && filament::idle(&live) {
                for field in ["filamentPresent", "trayNow", "amsBusy"] {
                    if !self.status[field].is_null() {
                        live[field] = self.status[field].clone();
                    }
                }
            }
        }
        self.finish()
    }
}

impl LocalWrite for Move {
    fn check(&self) -> Result<()> {
        if !self.w.alive.load(Ordering::Acquire) {
            return Err("Printer connection changed.".into());
        }
        if self.start.elapsed()
            > Duration::from_secs(if self.sent {
                300
            } else if self.automatic {
                5
            } else {
                14
            })
        {
            return Err("Timed out waiting for printer confirmation.".into());
        }
        Ok(())
    }
    fn confirmed(&self) -> bool {
        self.confirmed
    }
    fn refresh(&mut self) -> bool {
        if self.sent
            && self.refresh_at.elapsed()
                >= Duration::from_secs(if self.head == "nozzle" { 2 } else { 5 })
        {
            self.refresh_at = Instant::now();
            true
        } else {
            false
        }
    }
    fn on_report(&mut self, p: &Value, _: &str) -> Result<Option<Value>> {
        self.check()?;
        if p["command"] == "ams_change_filament" {
            if self.sent
                && text(&p["sequence_id"]) == self.seq
                && !matches!(
                    text(&p["result"]).to_lowercase().as_str(),
                    "" | "success" | "ok"
                )
            {
                return Err("Printer rejected the filament change.".into());
            }
            return Ok(None);
        }
        if p["command"] != "push_status" && !p["gcode_state"].is_string() {
            return Ok(None);
        }
        report::merge(&mut self.status, p);
        let s = &self.status;
        if s["state"].is_null() {
            return Ok(None);
        }
        if !filament::idle(s) || num(&s["printError"]).unwrap_or(0) != 0 {
            return Err("Printer is busy or reporting an error.".into());
        }
        if self.sent {
            let expected = if self.load { self.slot.as_str() } else { "" };
            if ready(s) && position(s, &self.head).as_deref() == Some(expected) {
                let since = self.observed.get_or_insert_with(Instant::now);
                self.confirmed = since.elapsed() >= Duration::from_secs(2)
                    && (if self.head == "nozzle" {
                        // Partial cooling reports omit an unchanged switch.
                        // The first observation required a real sensor transition.
                        external_sensor(s) == Some(self.load)
                            || num(&p["hw_switch_state"]).is_some()
                            || num(&p["ams"]["tray_now"]).is_some()
                    } else {
                        array(&p["device"]["extruder"]["info"]).iter().any(|h| {
                            num(&h["id"]) == Some(if self.head == "right" { 0 } else { 1 })
                                && !h["snow"].is_null()
                        })
                    });
            } else {
                self.observed = None
            }
            return Ok(None);
        }
        if s["amsBusy"] == true {
            return Err("The filament system is already busy.".into());
        }
        if !self.valid(s) {
            if self.automatic && position(s, &self.head).is_some_and(|slot| !slot.is_empty()) {
                return Err("Auto-load cancelled. Feed status changed.".into());
            }
            return Ok(None);
        }
        {
            let live = self.w.status.lock().unwrap();
            if !online(&live) || !self.valid(&live) {
                return Err("Printer status changed. Check the feed.".into());
            }
        }
        self.verify(&database::open(&self.w.dir)?)?;
        let payload = self.payload()?;
        self.sent = true;
        self.start = Instant::now();
        self.refresh_at = self.start;
        Ok(Some(payload))
    }
}
fn details(db: &rusqlite::Connection, id: &str) -> Result<Value> {
    let raw: String = db
        .query_row("SELECT details FROM spools WHERE id=?", [id], |r| r.get(0))
        .map_err(|_| "Select an available library spool.")?;
    Ok(serde_json::from_str(&raw)?)
}
pub(super) fn start_change(dir: &Path, w: &Worker, arg: &Value) -> Result<()> {
    if w.motion.lock().unwrap()["state"] == "pending" {
        return Err("A filament change is already running.".into());
    }
    if w.profile.mode != "LAN" {
        return Err("Filament controls require a LAN printer.".into());
    }
    if w.sync
        .lock()
        .unwrap()
        .as_object()
        .unwrap()
        .values()
        .any(|v| v["state"] == "pending")
    {
        return Err("Wait for the settings update.".into());
    }
    let slot = text(&arg["slot"]);
    let head = text(&arg["head"]);
    let load = match arg["action"].as_str() {
        Some("load") => true,
        Some("unload") => false,
        _ => return Err("Invalid action.".into()),
    };
    let db = database::open(dir)?;
    let id = text(&arg["spool"]);
    let spool = if !load && id.is_empty() {
        Value::Null
    } else {
        details(&db, &id)?
    };
    if load && (spool["archived"] == true || num(&spool["remaining"]).unwrap_or(0) == 0) {
        return Err("Choose a non-empty spool.".into());
    }
    let automatic = arg["afterUnload"].is_string();
    let previous = jobs::feeds(&db, &w.profile.serial)?[&slot].clone();
    if automatic {
        if arg["expectedSpool"] != spool {
            return Err("Auto-load cancelled. Spool details changed.".into());
        }
        let last = w.motion.lock().unwrap();
        let delay = num(&arg["delay"])
            .filter(|d| matches!(d, 5 | 10 | 15))
            .ok_or("Invalid auto-load delay.")?
            * 1000;
        let elapsed = now().saturating_sub(num(&last["completed"]).unwrap_or_default());
        if !load
            || last["state"] != "done"
            || last["action"] != "unload"
            || last["slot"] != slot
            || last["head"] != head
            || last["id"] != arg["afterUnload"]
            || previous.is_string()
            || elapsed < delay
            || elapsed > delay + 4500
            || last["connectionId"] != w.status.lock().unwrap()["connectionId"]
        {
            return Err("Auto-load cancelled. Verify the feed and load manually.".into());
        }
    } else if load && previous.is_string() && arg["previous"] != previous {
        return Err("Previous spool changed. Reopen Load.".into());
    }
    let mut job = Move {
        automatic,
        previous,
        w: WorkerSnapshot {
            dir: dir.into(),
            profile: w.profile.clone(),
            alive: w.alive.clone(),
            status: w.status.clone(),
        },
        slot: slot.clone(),
        head,
        load,
        spool,
        status: json!({}),
        sent: false,
        confirmed: false,
        seq: (now() % 1_000_000_000).to_string(),
        start: Instant::now(),
        refresh_at: Instant::now(),
        observed: None,
    };
    let s = w.status.lock().unwrap().clone();
    if !online(&s) || !job.valid(&s) {
        return Err("Wait for an idle LAN printer and check the selected feed.".into());
    }
    job.verify(&db)?;
    job.payload()?;
    let outcome = w.motion.clone();
    let sync = w.sync.clone();
    *outcome.lock().unwrap() = json!({"id":job.seq,"head":job.head,"connectionId":s["connectionId"],"state":"pending","slot":slot,"action":arg["action"],"message":"Follow the printer screen. Waiting for the filament sensor…"});
    thread::spawn(move || {
        let result = job.run();
        let mut state = outcome.lock().unwrap();
        if let Err(e) = result {
            state["state"] = json!("error");
            state["message"] = json!(format!(
                "{e} Check the printer before retrying. UMS kept the assignment."
            ));
            return;
        }
        state["completed"] = json!(now());
        state["state"] = json!("done");
        state["message"] = json!(if load {
            "Filament detected. Spool linked."
        } else {
            "Filament unloaded. Feed unlinked."
        });
        let mut results = sync.lock().unwrap();
        results.as_object_mut().unwrap().remove(&slot);
        if !load || job.status["trays"][&slot]["rfid"] == true {
            return;
        }
        results[&slot] = json!({"state":"pending","message":"Updating printer…"});
        drop(results);
        drop(state);
        let target = filament::target(&job.w.profile.model, &slot).unwrap();
        sync.lock().unwrap()[&slot] = match filament::update(&job.w, &slot, target, job.spool) {
            Ok(()) => {
                json!({"state":"confirmed","message":"Printer confirmed the filament settings."})
            }
            Err(e) => json!({"state":"unconfirmed","message":format!("Loaded. {e}")}),
        };
    });
    Ok(())
}

#[cfg(test)]
pub(super) fn simulated_changes(mut profile: Profile) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = database::open(dir.path())?;
    let spool = json!({"id":"test","name":"Spool","brand":"Generic","material":"PLA Basic","color":"#1188ee","temps":[190,230,45,65],"capacity":1000000,"remaining":760000,"cost":300,"plate":"Textured PEI","archived":false});
    database::apply(
        &mut db,
        dir.path(),
        0,
        database::Change::Save(serde_json::from_value(spool.clone())?),
    )?;
    let mut replacement = spool;
    replacement["id"] = json!("next");
    replacement["name"] = json!("Red");
    replacement["color"] = json!("#dd1122");
    database::apply(
        &mut db,
        dir.path(),
        1,
        database::Change::Save(serde_json::from_value(replacement)?),
    )?;
    db.execute(
        "INSERT INTO feeds VALUES(?,'ext','test')",
        [&profile.serial],
    )?;
    for (model, slot, head, action) in [
        ("A1 mini", "ext", "nozzle", "unload"),
        ("X2D", "a2", "left", "load"),
    ] {
        profile.model = model.into();
        let status = json!({"connection":"Online","state":"IDLE","seen":now(),"filamentPresent":true,"units":if model=="X2D"{1}else{0},"models":{"0":"AMS 2 Pro"},"trays":{"a2":{"reported":true,"empty":false}},"left":{"empty":true},"right":{"slot":"ext"}});
        let w = Worker {
            profile: profile.clone(),
            status: Arc::new(Mutex::new(status)),
            alive: Arc::new(AtomicBool::new(true)),
            motion: Arc::new(Mutex::new(Value::Null)),
            sync: Arc::new(Mutex::new(json!({}))),
        };
        let arg = json!({"action":action,"head":head,"slot":slot,"spool":"test"});
        start_change(dir.path(), &w, &arg)?;
        thread::sleep(Duration::from_millis(400));
        assert_eq!(w.motion.lock().unwrap()["state"], "pending");
        assert!(start_change(dir.path(), &w, &arg).is_err());
        assert_eq!(
            jobs::feeds(&db, &profile.serial)?[slot].is_string(),
            action == "unload"
        );
        for _ in 0..80 {
            if w.motion.lock().unwrap()["state"] != "pending" {
                break;
            }
            thread::sleep(Duration::from_millis(100))
        }
        let result = w.motion.lock().unwrap().clone();
        assert_eq!(result["state"], "done", "{result}");
        assert_eq!(
            jobs::feeds(&db, &profile.serial)?[slot].is_string(),
            action == "load"
        );
        if model == "A1 mini" {
            assert_eq!(w.status.lock().unwrap()["filamentPresent"], false);
            let mut follow = json!({"action":"load","head":head,"slot":slot,"spool":"next","expectedSpool":details(&db,"next")?,"delay":5,"afterUnload":result["id"]});
            assert!(
                start_change(dir.path(), &w, &follow).is_err(),
                "early timer"
            );
            thread::sleep(Duration::from_secs(5));
            follow["delay"] = json!(4);
            assert!(
                start_change(dir.path(), &w, &follow).is_err(),
                "invalid interval"
            );
            follow["delay"] = json!(5);
            w.status.lock().unwrap()["connectionId"] = json!("reconnected");
            assert!(
                start_change(dir.path(), &w, &follow).is_err(),
                "reconnected"
            );
            w.status.lock().unwrap()["connectionId"] = Value::Null;
            w.status.lock().unwrap()["state"] = json!("RUNNING");
            assert!(start_change(dir.path(), &w, &follow).is_err(), "printing");
            w.status.lock().unwrap()["state"] = json!("IDLE");
            start_change(dir.path(), &w, &follow)?;
            for _ in 0..100 {
                if w.motion.lock().unwrap()["state"] != "pending"
                    && w.sync.lock().unwrap()["ext"]["state"] == "confirmed"
                {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            assert_eq!(w.motion.lock().unwrap()["state"], "done");
            assert_eq!(w.status.lock().unwrap()["filamentPresent"], true);
            assert_eq!(jobs::feeds(&db, &profile.serial)?["ext"], "next");
            assert_eq!(w.sync.lock().unwrap()["ext"]["state"], "confirmed");
            assert!(start_change(dir.path(), &w, &follow).is_err(), "replay");
        }
    }
    assert_eq!(
        serde_json::to_value(database::load(&db)?)?["history"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_status_races_and_failed_acknowledgements() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut profile = super::super::tests::sample();
        profile.model = "A1 mini".into();
        let live =
            json!({"connection":"Online","state":"IDLE","seen":now(),"filamentPresent":true});
        let mut job = Move {
            w: WorkerSnapshot {
                dir: dir.path().into(),
                profile,
                alive: Arc::new(AtomicBool::new(true)),
                status: Arc::new(Mutex::new(live)),
            },
            slot: "ext".into(),
            head: "nozzle".into(),
            load: false,
            spool: Value::Null,
            previous: Value::Null,
            automatic: false,
            status: json!({}),
            sent: false,
            confirmed: false,
            seq: "7".into(),
            start: Instant::now(),
            refresh_at: Instant::now(),
            observed: None,
        };
        let report = json!({"command":"push_status","gcode_state":"IDLE","hw_switch_state":1});
        assert!(job
            .on_report(&json!({"gcode_state":"RUNNING"}), "A1 mini")
            .is_err());
        job.w.status.lock().unwrap()["seen"] = json!(0);
        assert!(job.on_report(&report, "A1 mini").is_err());
        assert!(!job.sent);
        job.w.status.lock().unwrap()["seen"] = json!(now());
        assert!(job.on_report(&report, "A1 mini")?.is_some());
        assert!(job.on_report(&report, "A1 mini")?.is_none());
        assert!(job
            .on_report(
                &json!({"command":"ams_change_filament","sequence_id":"7","result":"fail"}),
                "A1 mini"
            )
            .is_err());
        assert!(!job.confirmed);
        job.w.profile.mode = "Cloud".into();
        assert!(controls(&job.w.profile, &job.status, &json!({})).is_null());
        let cloud = job.w.profile.clone();
        assert!(transport::session(&cloud, |_| true, Some(&mut job)).is_err());
        Ok(())
    }
    #[test]
    fn gates_and_sensor_routes() {
        let mut live = json!({"state":"IDLE","filamentPresent":false});
        assert_eq!(
            options("A1 mini", &live, "ext", false)["load"],
            json!(["nozzle"])
        );
        live["trayNow"] = json!(254);
        assert_eq!(
            options("A1 mini", &live, "ext", true)["load"],
            json!(["nozzle"])
        );
        live["trayNow"] = json!(255);
        live["filamentPresent"] = json!(true);
        assert_eq!(options("A1 mini", &live, "ext", true)["unload"], "nozzle");
        for state in ["RUNNING", "PAUSE", "PREPARE", "SLICING", "UNKNOWN"] {
            live["state"] = json!(state);
            assert!(options("A1 mini", &live, "ext", true)["unload"].is_null());
            assert_eq!(options("A1 mini", &live, "ext", false)["load"], json!([]));
        }
        let mut dual = json!({"state":"IDLE"});
        report::merge(
            &mut dual,
            &json!({"vir_slot":[{"id":254}],"device":{"extruder":{"info":[{"id":0,"snow":65024},{"id":1,"snow":65535}]}}}),
        );
        assert_eq!(options("X2D", &dual, "ext2", true)["unload"], "right");
        assert_eq!(options("X2D", &dual, "ext", false)["load"], json!(["left"]));
        assert!(options("X2D", &dual, "ext", true)["unload"].is_null());
        dual["amsBusy"] = json!(true);
        assert!(options("X2D", &dual, "ext2", true)["unload"].is_null());
        assert!(options("unknown", &dual, "ext", false).is_null());
    }
}

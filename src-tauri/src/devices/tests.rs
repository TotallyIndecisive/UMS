use super::*;
pub(super) fn sample() -> Profile {
    Profile {
        cameras: vec![],
        serial: "TEST123456".into(),
        name: "Test".into(),
        mode: "LAN".into(),
        model: "X2D".into(),
        ip: "192.168.1.2".into(),
        uid: String::new(),
        secret: "12345678".into(),
        china: false,
    }
}
#[test]
#[ignore = "requires an explicitly provided X2D Cloud profile"]
fn live_x2d() -> Result<()> {
    let path = std::env::var("UMS_TEST_PROFILE")?;
    let profiles: Vec<Profile> = serde_json::from_slice(&fs::read(path)?)?;
    let d = profiles
        .iter()
        .find(|p| p.mode == "Cloud" && p.model == "X2D")
        .unwrap();
    d.validate()?;
    let devices = transport::api(&d.secret, d.china, "iot-service/api/user/bind")
        .ok_or("Cannot list account printers")?;
    assert!(array(&devices["devices"])
        .iter()
        .any(|v| v["dev_id"] == d.serial));
    let uid = transport::api(&d.secret, d.china, "design-user-service/my/preference")
        .ok_or("Cannot confirm account")?;
    assert!(text(&uid["uid"]) == d.uid);
    let data = transport::api(
        &d.secret,
        d.china,
        &format!("user-service/my/tasks?deviceId={}&limit=15", d.serial),
    )
    .ok_or("Cannot retrieve tasks")?;
    println!(
        "Cloud history endpoint returned {} task records",
        array(&data["hits"]).len()
    );
    let mut s = json!({});
    let mut count = 0;
    let start = std::time::Instant::now();
    transport::listen(d, |report| {
        if let Some(p) = report {
            report::merge(&mut s, &p);
            count += 1
        }
        start.elapsed().as_secs() < 20 && (count < 2 || s["bed"].is_null())
    })?;
    println!(
        "Reports {count}, state {}, bed {}, left {}, right {}, AMS {}",
        s["state"], s["bed"], s["left"]["temp"], s["right"]["temp"], s["models"]["0"]
    );
    assert!(!s["bed"].is_null() && !s["left"]["temp"].is_null() && !s["right"]["temp"].is_null());
    Ok(())
}
#[test]
fn partial_reports_and_accessory_removal() {
    let mut s = json!({});
    report::merge(
        &mut s,
        &json!({"gcode_state":"FINISH","mapping":[0,65280],"device":{"bed":{"info":{"temp":3932188}},"extruder":{"info":[{"id":1,"temp":14417954},{"id":0,"temp":36}]}},"ams":{"ams_exist_bits":"1","ams":[{"id":"0","info":"03","tray":[{"id":"2","tray_type":"PLA"}]}]}}),
    );
    assert_eq!(s["models"]["0"], "AMS 2 Pro");
    assert_eq!(s["trays"]["a2"]["material"], "PLA");
    assert_eq!(s["left"]["target"], 220);
    assert_eq!(s["bed"], 28);
    report::merge(
        &mut s,
        &json!({"gcode_state":"RUNNING","ams":{"ams_exist_bits":"0"},"bed_temper":48}),
    );
    assert_eq!(s["units"], 0);
    assert_eq!(s["right"]["temp"], 36);
    assert!(s["mapping"].is_null());
}
#[test]
fn dual_cloud_usage_is_atomic_and_idempotent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = sample();
    d.mode = "Cloud".into();
    let mut db = database::open(dir.path())?;
    for (i, slot) in ["a2", "ext2"].iter().enumerate() {
        let value = json!({"id":slot,"name":slot,"material":"PLA Basic","brand":"Generic","color":"#777777","capacity":1000000,"remaining":5000,"cost":100,"plate":"Textured PEI","temps":[180,220,50,65],"archived":false});
        database::apply(
            &mut db,
            dir.path(),
            i as i64,
            database::Change::Save(serde_json::from_value(value)?),
        )?;
        db.execute(
            "INSERT INTO feeds VALUES(?1,?2,?2)",
            [&d.serial.as_str(), slot],
        )?;
    }
    let mut state = json!({"state":"FINISH","task":123,"mapping":["ext2","a2"]});
    assert!(jobs::observe(&mut db, &d, &state)?.is_none());
    assert!(jobs::history(&db)?.is_empty());
    state["state"] = json!("RUNNING");
    jobs::observe(&mut db, &d, &state)?;
    drop(db);
    let mut db = database::open(dir.path())?;
    state["state"] = json!("FINISH");
    let job = jobs::observe(&mut db, &d, &state)?.unwrap();
    let data = json!({"hits":[{"id":"123","status":2,"deviceId":d.serial,"weight":12.1,"amsDetailMapping":[{"ams":2,"weight":10},{"ams":255,"weight":2.1}]}]});
    let usage = jobs::cloud(&job, &data).unwrap();
    assert_eq!(usage, vec![("a2".into(), 10000), ("ext2".into(), 2100)]);
    let id = text(&job["id"]);
    assert!(jobs::settle(
        &mut db,
        &id,
        &[("ext2".into(), 1000), ("missing".into(), 1000)],
        false
    )
    .is_err());
    jobs::settle(&mut db, &id, &usage, false)?;
    assert!(jobs::settle(&mut db, &id, &usage, true).is_err());
    assert!(jobs::observe(&mut db, &d, &state)?.is_none());
    assert_eq!(jobs::history(&db)?.len(), 1);
    let lib = serde_json::to_value(database::load(&db)?)?;
    assert_eq!(lib["spools"][0]["remaining"], 2900);
    assert_eq!(lib["spools"][1]["remaining"], 0);
    assert_eq!(lib["history"][2]["delta"], -5000);
    Ok(())
}
#[test]
fn lan_plates_and_failed_print_retention() -> Result<()> {
    let xml = r#"<config><plate><metadata key="index" value="1"/><filament id="1" used_g="12.5"/></plate><plate><metadata key="index" value="2"/><filament id="1" used_g="1.234"/></plate></config>"#;
    let mut job =
        json!({"file":"plate_2.gcode","units":0,"model":"A1 mini","feeds":{"ext":"blue"}});
    assert_eq!(jobs::sliced(&job, xml), Some(vec![("blue".into(), 1234)]));
    job["units"] = json!(1);
    assert!(jobs::sliced(&job, xml).is_none());
    let dir = tempfile::tempdir()?;
    let mut db = database::open(dir.path())?;
    let mut d = sample();
    for i in 1..=16 {
        d.serial = format!("SERIAL{}", i % 2);
        jobs::observe(&mut db, &d, &json!({"state":"RUNNING","task":i,"title":i}))?;
        jobs::observe(&mut db, &d, &json!({"state":"FAILED","task":i}))?;
    }
    let history = jobs::history(&db)?;
    assert_eq!(history.len(), 15);
    assert_eq!(history[14]["title"], 2);
    assert!(history.iter().all(|h| h["status"] == "stopped"));
    Ok(())
}

#[test]
#[ignore = "run with npm run test:lan and a local TLS simulator"]
fn simulated_lan() -> Result<()> {
    let mut d = sample();
    d.ip = "127.0.0.1".into();
    d.model = "A1 mini".into();
    let mut status = json!({});
    let start = std::time::Instant::now();
    transport::listen(&d, |packet| {
        if let Some(report) = packet {
            report::merge(&mut status, &report)
        }
        start.elapsed().as_secs() < 8 && status["bed"] != 55
    })?;
    assert_eq!(status["nozzle"], 215);
    assert_eq!(status["bed"], 55);
    assert_eq!(status["state"], "RUNNING");
    assert_eq!(status["units"], 0);
    for (model, slot) in [
        ("A1 mini", "ext"),
        ("X2D", "ext"),
        ("X2D", "ext2"),
        ("X2D", "a0"),
        ("X2D", "a1"),
        ("X2D", "a2"),
        ("X2D", "a3"),
        ("X2D", "a6"),
    ] {
        d.model = model.into();
        let mut change = filament::Change::new(
            &json!({"brand":"Anycubic","material":"PLA Basic","color":"#1188ee","temps":[190,230,45,65]}),
            filament::target(model, slot).unwrap(),
            Arc::new(AtomicBool::new(true)),
        )?;
        transport::session(&d, |_| true, Some(&mut change))?;
        assert!(change.confirmed);
    }
    motion::simulated_changes(d)?;
    Ok(())
}

#[test]
fn camera_storage_and_isolation() -> Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let mut d = sample();
    d.model = "A1 mini".into();
    d.mode = "Cloud".into();
    d.uid = "1".into();
    d.secret.clear();
    store(dir.path(), &[d.clone()])?;
    let fleet = Fleet::default();
    let request = json!({"serial":d.serial,"ip":"192.168.1.18","user":"test","password":"private-camera-password","model":"C110","standard":true,"name":"","id":""});
    let mut invalid = request.clone();
    invalid["ip"] = json!("8.8.8.8");
    assert!(command(dir.path(), &fleet, "camera", invalid).is_err());
    let result = command(dir.path(), &fleet, "camera", request.clone())?;
    assert!(!result.to_string().contains("private-camera-password"));
    let mut edit = request;
    edit["password"] = json!("");
    edit["id"] = result["devices"][0]["cameras"][0]["id"].clone();
    edit["name"] = json!("Desk");
    command(dir.path(), &fleet, "camera", edit)?;
    let path = dir.path().join("printer-profiles.json");
    #[cfg(unix)]
    assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
    let stored: Vec<Profile> = serde_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(stored[0].cameras[0].password, "private-camera-password");
    command(dir.path(), &fleet, "remove", json!({"serial":d.serial}))?;
    assert!(!fs::read_to_string(path)?.contains("private-camera-password"));
    Ok(())
}

#[test]
fn video_reports_only_expose_local_address() {
    let mut status = json!({});
    report::merge(
        &mut status,
        &json!({"ipcam":{"rtsp_url":"rtsps://u:hidden@192.168.1.5:322/streaming/live/1"}}),
    );
    assert_eq!(status["localIp"], "192.168.1.5");
    assert!(!status.to_string().contains("hidden"));
    report::merge(&mut status, &json!({"ipcam":{"rtsp_url":"disable"}}));
    assert_eq!(status["videoDisabled"], true);
}

#[test]
fn offline_link_retry_and_unlink() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = sample();
    d.mode = "Cloud".into();
    d.uid = "1".into();
    d.secret.clear();
    store(dir.path(), &[d.clone()])?;
    let fleet = Fleet::default();
    let db = database::open(dir.path())?;
    let spool = json!({"id":"blue","name":"Ocean","material":"PLA Basic","brand":"Generic","color":"#1188ee","temps":[190,230,45,65],"archived":false});
    db.execute("INSERT INTO spools VALUES('blue',?1)", [spool.to_string()])?;
    let link = json!({"serial":d.serial,"slot":"ext2","spool":"blue","sync":true});
    let first = command(dir.path(), &fleet, "link", link.clone())?;
    assert_eq!(first["devices"][0]["feeds"]["ext2"], "blue");
    db.execute("INSERT INTO active_jobs VALUES(?1,'{}')", [&d.serial])?;
    for attempt in 0..2 {
        for _ in 0..100 {
            let list = command(dir.path(), &fleet, "list", json!({}))?;
            if list["devices"][0]["sync"]["ext2"]["state"] == "unconfirmed" {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let list = command(dir.path(), &fleet, "list", json!({}))?;
        assert_eq!(list["devices"][0]["sync"]["ext2"]["state"], "unconfirmed");
        if attempt == 0 {
            command(dir.path(), &fleet, "link", link.clone())?;
        }
    }
    let job: String = db.query_row("SELECT job FROM active_jobs", [], |row| row.get(0))?;
    assert_eq!(job, "{}");
    let end = command(
        dir.path(),
        &fleet,
        "link",
        json!({"serial":d.serial,"slot":"ext2","spool":"","sync":true}),
    )?;
    assert_eq!(end["devices"][0]["feeds"], json!({}));
    assert_eq!(end["devices"][0]["sync"], json!({}));
    Ok(())
}

#[test]
fn paired_x2d_lan_finishes_before_cloud() -> Result<()> {
    use database::shared;
    let mac = tempfile::tempdir()?;
    let tablet = tempfile::tempdir()?;
    let mut a = database::open(mac.path())?;
    let mut b = database::open(tablet.path())?;
    let mut d = sample();
    for (i, slot) in ["a2", "ext2"].iter().enumerate() {
        let value = json!({"id":slot,"name":slot,"material":"PLA Basic","brand":"Generic","color":"#777777","capacity":1000000,"remaining":240000,"cost":100,"plate":"Textured PEI","temps":[180,220,50,65],"archived":false});
        database::apply(
            &mut a,
            mac.path(),
            i as i64,
            database::Change::Save(serde_json::from_value(value)?),
        )?;
        a.execute(
            "INSERT INTO feeds VALUES(?1,?2,?2)",
            [&d.serial.as_str(), slot],
        )?;
    }
    let mut initial = shared::request(&b)?;
    initial["choice"] = json!("host");
    let first = shared::exchange(&mut a, &initial, mac.path())?;
    shared::receive(&mut b, &initial, &first, tablet.path())?;
    let mut lan = json!({"state":"RUNNING","start":1764200000,"lan":321});
    let mut cloud = json!({"state":"RUNNING","start":1764200000,"task":42});
    jobs::observe(&mut b, &d, &lan)?;
    lan["state"] = json!("FINISH");
    let mobile = jobs::observe(&mut b, &d, &lan)?.unwrap();
    let usage = vec![("a2".into(), 14000), ("ext2".into(), 10000)];
    jobs::settle(&mut b, &text(&mobile["id"]), &usage, false)?;
    d.mode = "Cloud".into();
    jobs::observe(&mut a, &d, &cloud)?;
    let req = shared::request(&b)?;
    let waiting = shared::exchange(&mut a, &req, mac.path())?;
    shared::receive(&mut b, &req, &waiting, tablet.path())?;
    assert_eq!(shared::request(&b)?["jobs"], req["jobs"]);
    cloud["state"] = json!("FINISH");
    let desktop = jobs::observe(&mut a, &d, &cloud)?.unwrap();
    jobs::settle(&mut a, &text(&desktop["id"]), &usage, false)?;
    let reply = shared::exchange(&mut a, &req, mac.path())?;
    shared::receive(&mut b, &req, &reply, tablet.path())?;
    assert_eq!(shared::request(&b)?["jobs"], json!([]));
    for db in [&a, &b] {
        let library = serde_json::to_value(database::load(db)?)?;
        let spools = library["spools"].as_array().unwrap();
        for (id, balance) in [("a2", 226000), ("ext2", 230000)] {
            assert_eq!(
                spools.iter().find(|s| s["id"] == id).unwrap()["remaining"],
                balance
            );
        }
        assert_eq!(library["history"].as_array().unwrap().len(), 4);
        assert_eq!(jobs::history(db)?.len(), 1);
    }
    Ok(())
}

use super::*;
fn sample() -> Spool {
    Spool {
        id: "id".into(),
        name: "Blue".into(),
        brand: "Generic".into(),
        material: "PLA Basic".into(),
        color: "#0044ff".into(),
        capacity: 1000000,
        remaining: 5123,
        cost: 1999,
        plate: "Textured PEI".into(),
        temps: [190, 220, 50, 65],
        archived: false,
    }
}
#[test]
fn durable_adjustments_restore_and_rollback() -> Result<()> {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let mut db = open(&dir)?;
    assert!(load(&db)?.spools.is_empty());
    let mut s = sample();
    let original = apply(&mut db, &dir, 0, Change::Save(s.clone()))?;
    assert!(apply(&mut db, &dir, 0, Change::Delete(s.id.clone())).is_err());
    s.remaining = 0;
    s.archived = true;
    let archived = apply(&mut db, &dir, 1, Change::Save(s.clone()))?;
    assert_eq!(archived.history[1].delta, -5123);
    drop(db);
    let mut db = open(&dir)?;
    assert!(load(&db)?.spools[0].archived);
    s.archived = false;
    s.remaining = 5123;
    let corrected = apply(&mut db, &dir, 2, Change::Save(s.clone()))?;
    assert_eq!(corrected.history[2].delta, 5123);
    let mut corrupt = original.clone();
    corrupt.history[0].delta = -1;
    assert!(apply(&mut db, &dir, 3, Change::Restore(corrupt)).is_err());
    assert_eq!(load(&db)?.history.len(), 3);
    let restored = apply(&mut db, &dir, 3, Change::Restore(original))?;
    assert_eq!(restored.history.len(), 1);
    let path = fs::read_dir(dir.join("backups"))?.next().unwrap()?.path();
    let backup: Library = serde_json::from_slice(&fs::read(path)?)?;
    assert_eq!(backup.history.len(), 3);
    let deleted = apply(&mut db, &dir, 4, Change::Delete(s.id))?;
    assert!(deleted.spools.is_empty() && deleted.history.is_empty());
    assert_eq!(
        apply(&mut db, &dir, 5, Change::Restore(backup))?.spools[0].remaining,
        5123
    );
    drop(db);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn invalid_edits_do_not_change_data() -> Result<()> {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let mut db = open(&dir)?;
    let mut s = sample();
    apply(&mut db, &dir, 0, Change::Save(s.clone()))?;
    s.remaining = s.capacity + 1;
    assert!(apply(&mut db, &dir, 1, Change::Save(s.clone())).is_err());
    s.remaining = 20;
    s.id = "another".into();
    assert!(apply(&mut db, &dir, 1, Change::Save(s.clone())).is_err());
    s.name = "new".into();
    s.temps = [220, 180, 0, 80];
    assert!(apply(&mut db, &dir, 1, Change::Save(s)).is_err());
    assert_eq!(load(&db)?.spools[0].remaining, 5123);
    drop(db);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn paired_prints_are_settled_once_even_after_replay() -> Result<()> {
    use serde_json::json;
    let host = tempfile::tempdir()?;
    let client = tempfile::tempdir()?;
    let mut a = open(host.path())?;
    let mut b = open(client.path())?;
    apply(&mut a, host.path(), 0, Change::Save(sample()))?;
    let mut init = shared::request(&b)?;
    init["choice"] = json!("host");
    let first = shared::exchange(&mut a, &init, host.path())?;
    shared::receive(&mut b, &init, &first, client.path())?;
    for (db, id) in [(&a, "one"), (&b, "two")] {
        let job = json!({"id":id,"serial":"MINI01","task":55,"start":123,"status":"pending","feeds":{"ext":"id"}});
        db.execute(
            "INSERT INTO prints VALUES(?,?)",
            params![id, job.to_string()],
        )?;
    }
    let lines = vec![("id".into(), 1000)];
    crate::devices::jobs::settle(&mut b, "two", &lines, false)?;
    assert_eq!(load(&b)?.spools[0].remaining, 5123);
    let request = shared::request(&b)?;
    shared::exchange(&mut a, &request, host.path())?;
    assert!(crate::devices::jobs::settle(&mut a, "one", &lines, false).is_err());
    a.execute("DELETE FROM prints", [])?;
    let retry = shared::exchange(&mut a, &request, host.path())?;
    shared::receive(&mut b, &request, &retry, client.path())?;
    for db in [&a, &b] {
        assert_eq!(load(db)?.spools[0].remaining, 4123);
        assert_eq!(load(db)?.history.len(), 2);
        assert!(shared::paid(db, &json!({"serial":"MINI01","start":123}))?);
        assert!(!shared::paid(
            db,
            &json!({"serial":"MINI01","task":56,"start":124})
        )?);
    }
    Ok(())
}

#[test]
fn stale_offline_balance_cannot_replace_mac_deduction() -> Result<()> {
    use serde_json::json;
    let host = tempfile::tempdir()?;
    let client = tempfile::tempdir()?;
    let mut a = open(host.path())?;
    let mut b = open(client.path())?;
    apply(&mut a, host.path(), 0, Change::Save(sample()))?;
    let mut req = shared::request(&b)?;
    req["choice"] = json!("host");
    let first = shared::exchange(&mut a, &req, host.path())?;
    shared::receive(&mut b, &req, &first, client.path())?;
    let mut edit = sample();
    edit.remaining = 4100;
    let revision = load(&b)?.revision;
    apply(&mut b, client.path(), revision, Change::Save(edit))?;
    deduct(&a, &[("id".into(), 1000)])?;
    let mut req = shared::request(&b)?;
    for choice in ["", "local"] {
        req["choice"] = json!(choice);
        let result = shared::exchange(&mut a, &req, host.path())?;
        assert_eq!(result["conflicts"][0], "spool/id");
    }
    req["choice"] = json!("host");
    let reply = shared::exchange(&mut a, &req, host.path())?;
    shared::receive(&mut b, &req, &reply, client.path())?;
    assert_eq!(load(&b)?.spools[0].remaining, 4123);
    Ok(())
}

#[test]
fn legacy_upgrade_and_atomic_catalogue_batch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let legacy = Connection::open(dir.path().join("ums.sqlite"))?;
    legacy.execute_batch(include_str!("../../migrations/001.sql"))?;
    drop(legacy);
    let mut db = open(dir.path())?;
    let products = std::collections::BTreeMap::from([("12345".to_owned(), sample())]);
    assert!(apply(
        &mut db,
        dir.path(),
        0,
        Change::Batch {
            spools: vec![sample(), sample()],
            products: products.clone()
        }
    )
    .is_err());
    assert!(load(&db)?.spools.is_empty());
    let saved = apply(
        &mut db,
        dir.path(),
        0,
        Change::Batch {
            spools: vec![sample()],
            products,
        },
    )?;
    assert_eq!(saved.history.len(), 1);
    assert_eq!(saved.products["12345"].color, "#0044ff");
    Ok(())
}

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

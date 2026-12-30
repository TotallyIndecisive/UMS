// Each paired library has a single settlement authority. The other installation
// submits observations, never balances calculated from those observations.
use super::*;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn get(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT v FROM sync_state WHERE k=?", [key], |r| r.get(0))
        .optional()?)
}
pub fn set(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO sync_state VALUES(?,?)",
        [key, value],
    )?;
    Ok(())
}
pub fn follower(db: &Connection) -> Result<bool> {
    Ok(matches!(
        get(db, "role")?.as_deref(),
        Some("client" | "joining")
    ))
}

pub(super) fn products(db: &Connection) -> Result<BTreeMap<String, Spool>> {
    let mut out = BTreeMap::new();
    for row in db
        .prepare("SELECT code,details FROM products")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
    {
        let (code, data) = row?;
        out.insert(code, serde_json::from_str(&data)?);
    }
    Ok(out)
}
pub(super) fn save_products(db: &Connection, list: &BTreeMap<String, Spool>) -> Result<()> {
    for (code, s) in list {
        if code.trim().is_empty() || code.len() > 256 || code.starts_with("ums1:") {
            return Err("Invalid catalogue code.".into());
        }
        db.execute(
            "INSERT OR REPLACE INTO products VALUES(?,?)",
            params![code, serde_json::to_string(s)?],
        )?;
    }
    Ok(())
}

fn keys(j: &Value) -> Vec<String> {
    let mut ids = vec![];
    for field in ["task", "start", "lan"] {
        if let Some(n) = j[field]
            .as_u64()
            .or_else(|| j[field].as_str()?.parse().ok())
            .filter(|n| *n > 0)
        {
            ids.push(json!([j["serial"], field, n]).to_string())
        }
    }
    if let Some(id) = j["id"].as_str() {
        ids.push(json!([j["serial"], "uuid", id]).to_string())
    }
    ids
}
pub fn paid(db: &Connection, j: &Value) -> Result<bool> {
    for key in keys(j) {
        if db.query_row(
            "SELECT EXISTS(SELECT 1 FROM settled WHERE identity=?)",
            [key],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn remember(db: &Connection, j: &Value) -> Result<()> {
    for key in keys(j) {
        db.execute(
            "INSERT OR IGNORE INTO settled VALUES(?,?)",
            params![key, j["id"].as_str().ok_or("Missing job ID")?],
        )?;
    }
    Ok(())
}
pub fn queue(db: &Connection, j: &Value, lines: &[(String, i64)], manual: bool) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO outbox VALUES(?,?)",
        params![
            j["id"].as_str(),
            json!({"job":j,"lines":lines,"manual":manual}).to_string()
        ],
    )?;
    Ok(())
}
fn rows(db: &Connection, sql: &str) -> Result<Vec<Value>> {
    let mut out = vec![];
    for row in db.prepare(sql)?.query_map([], |r| r.get::<_, String>(0))? {
        out.push(serde_json::from_str(&row?)?)
    }
    Ok(out)
}
fn same(a: &Value, b: &Value) -> bool {
    let ids = keys(a);
    keys(b).iter().any(|k| ids.contains(k))
}
fn accept(db: &Connection, p: &Value) -> Result<()> {
    let incoming = &p["job"];
    if paid(db, incoming)? {
        remember(db, incoming)?;
        return Ok(());
    }
    let id = incoming["id"].as_str().ok_or("Missing print ID")?;
    let jobs = rows(db, "SELECT job FROM prints")?;
    let matched = jobs.iter().find(|j| same(incoming, j));
    let mut job = matched.unwrap_or(incoming).clone();
    if paid(db, &job)? || matched.is_some_and(|j| j["status"] != "pending") {
        return Ok(());
    }
    // An unmatched observation can be the same job seen via another protocol.
    // Never infer equivalence from a filename or the wall clock.
    if matched.is_none() {
        job["review"] = json!(true);
        job["remote"] = json!(true);
        job["status"] = json!(if incoming["status"] == "stopped" {
            "stopped"
        } else {
            "pending"
        });
        job["id"] = json!(id);
    } else {
        let manual = p["manual"] == true;
        let lines: Vec<(String, i64)> = serde_json::from_value(p["lines"].clone())?;
        if lines.is_empty()
            || (!manual
                && (incoming["review"] == true
                    || job["review"] == true
                    || job["feeds"] != incoming["feeds"]))
        {
            return Ok(());
        }
        if manual
            && job["id"] != incoming["id"]
            && (job["feeds"] != incoming["feeds"] || job["review"] == true)
        {
            return Ok(());
        }
        if !manual && (keys(incoming).len() < 2 || keys(&job).len() < 2) {
            return Ok(());
        }
        job["receipt"] = deduct(db, &lines)?;
        job["status"] = json!(if manual { "manual" } else { "deducted" });
        remember(db, &job)?;
        remember(db, incoming)?;
    }
    db.execute(
        "INSERT OR REPLACE INTO prints VALUES(?,?)",
        params![job["id"].as_str(), job.to_string()],
    )?;
    db.execute("DELETE FROM prints WHERE rowid NOT IN (SELECT rowid FROM prints ORDER BY rowid DESC LIMIT 15)",[])?;
    Ok(())
}

// Snapshot records have stable keys. Local appearance and all connection
// secrets are deliberately outside this allowlist.
fn records(db: &Connection) -> Result<Value> {
    let mut lib = load(db)?;
    let mut out = json!({"currency":lib.prefs.currency});
    let mut history: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for e in lib.history {
        history.entry(e.spool.clone()).or_default().push(e)
    }
    for s in lib.spools.drain(..) {
        out[format!("spool/{}", s.id)] = json!([s, history.remove(&s.id).unwrap_or_default()]);
    }
    for (code, s) in lib.products {
        out[format!("product/{code}")] = json!(s)
    }
    for row in db
        .prepare("SELECT serial,slot,spool FROM feeds")?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
    {
        let (s, k, v) = row?;
        out[format!("feed/{s}/{k}")] = json!(v)
    }
    Ok(out)
}

fn install(db: &Connection, data: &Value) -> Result<()> {
    let mut prefs = load(db)?.prefs;
    prefs.currency = serde_json::from_value(data["currency"].clone())?;
    let old = records(db)?;
    if &old == data {
        return Ok(());
    }
    for k in old
        .as_object()
        .unwrap()
        .keys()
        .chain(data.as_object().unwrap().keys())
    {
        if old[k] != data[k] {
            if let Some((serial, _)) = k.strip_prefix("feed/").and_then(|s| s.split_once('/')) {
                db.execute("UPDATE active_jobs SET job=json_set(job,'$.review',json('true')) WHERE serial=?",[serial])?;
            }
        }
    }
    db.execute("DELETE FROM feeds", [])?;
    for key in old.as_object().unwrap().keys() {
        if data[key].is_null() {
            if let Some(id) = key.strip_prefix("spool/") {
                db.execute("DELETE FROM spools WHERE id=?", [id])?;
            }
        }
    }
    db.execute("DELETE FROM products", [])?;
    let mut products = BTreeMap::new();
    for (k, v) in data.as_object().ok_or("Invalid inventory")? {
        if let Some(code) = k.strip_prefix("product/") {
            products.insert(code.into(), serde_json::from_value(v.clone())?);
        }
        if let Some(id) = k.strip_prefix("spool/") {
            if old[k] == *v {
                continue;
            }
            let (s, entries): (Spool, Vec<Entry>) = serde_json::from_value(v.clone())?;
            if s.id != id {
                return Err("Invalid spool identity".into());
            }
            put(db, &s)?;
            db.execute("DELETE FROM filament_transactions WHERE spool=?", [id])?;
            for h in entries {
                if h.spool != id {
                    return Err("Invalid ledger".into());
                }
                record(db, &h)?;
            }
        }
    }
    save_products(db, &products)?;
    for (k, v) in data.as_object().unwrap() {
        if let Some(feed) = k.strip_prefix("feed/") {
            let (serial, slot) = feed.split_once('/').ok_or("Invalid assignment")?;
            db.execute(
                "INSERT INTO feeds VALUES(?,?,?)",
                params![serial, slot, v.as_str()],
            )?;
        }
    }
    db.execute(
        "UPDATE settings SET prefs=?,revision=revision+1",
        [serde_json::to_string(&prefs)?],
    )?;
    validate(&load(db)?)?;
    Ok(())
}

pub fn request(db: &Connection) -> Result<Value> {
    let base: Value = serde_json::from_str(&get(db, "base")?.unwrap_or_else(|| "{}".into()))?;
    let current = records(db)?;
    let mut patch = json!({});
    for key in base
        .as_object()
        .unwrap()
        .keys()
        .chain(current.as_object().unwrap().keys())
    {
        if current[key] != base[key] {
            patch[key] = json!([base[key], current[key]])
        }
    }
    Ok(
        json!({"patch":patch,"jobs":rows(db,"SELECT payload FROM outbox ORDER BY rowid")?,"first":base["currency"].is_null()}),
    )
}

pub fn exchange(db: &mut Connection, req: &Value, dir: &Path) -> Result<Value> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut data = records(&tx)?;
    let before = data.clone();
    let first = req["first"] == true;
    let mut conflicts = vec![];
    let choice = req["choice"].as_str().unwrap_or("");
    if first && !matches!(choice, "merge" | "host") {
        return Err("Select a library to start pairing.".into());
    }
    for (k, pair) in req["patch"].as_object().ok_or("Invalid patch")? {
        if first && (choice == "host" || k == "currency" || k.starts_with("feed/")) {
            continue;
        }
        let current = &data[k];
        if current == &pair[1] {
            continue;
        }
        if current != &pair[0] {
            if choice == "host" || first {
                continue;
            }
            // Prefer explicit resolution. A stale balance must never undo a print.
            if choice != "local"
                || k.starts_with("spool/")
                    && (current[1] != pair[0][1] || current.is_null() || pair[1].is_null())
            {
                conflicts.push(k.clone());
                continue;
            }
        }
        if pair[1].is_null() {
            data.as_object_mut().unwrap().remove(k);
        } else {
            data[k] = pair[1].clone()
        }
    }
    // Two different rows may both claim one physical spool. Resolve the whole
    // assignment set together rather than applying half a slot move.
    let mut seen = HashSet::new();
    let bad_link = data.as_object().unwrap().iter().any(|(k, v)| {
        k.starts_with("feed/")
            && (!seen.insert(v.to_string())
                || data[format!("spool/{}", v.as_str().unwrap_or_default())].is_null())
    });
    if bad_link {
        if choice == "host" {
            data.as_object_mut()
                .unwrap()
                .retain(|k, _| !k.starts_with("feed/"));
            for (k, v) in before.as_object().unwrap() {
                if k.starts_with("feed/") {
                    let spool = format!("spool/{}", v.as_str().unwrap_or_default());
                    if data[&spool].is_null() {
                        data[&spool] = before[&spool].clone();
                    }
                    data[k] = v.clone()
                }
            }
        } else {
            conflicts.push("Loaded filament".into())
        }
    }
    let mut names = HashSet::new();
    for (k, v) in data.as_object().unwrap() {
        if k.starts_with("spool/") {
            let name = v[0]["name"].as_str().unwrap_or_default();
            if !names.insert(name.trim().to_lowercase()) {
                conflicts.push(format!("Rename duplicate spool · {name}"))
            }
        }
    }
    if !conflicts.is_empty() {
        return Ok(json!({"conflicts":conflicts}));
    }
    if first && before != data {
        backup(dir, &load(&tx)?)?;
    }
    install(&tx, &data)?;
    // The tablet can see FINISH before the Mac. Keep its observations until
    // the primary also reaches a terminal state and can compare the routes.
    let active = rows(&tx, "SELECT job FROM active_jobs")?;
    let mut deferred = vec![];
    for p in req["jobs"].as_array().ok_or("Invalid print observations")? {
        if active.iter().any(|j| same(j, &p["job"])) && !paid(&tx, &p["job"])? {
            deferred.push(p["job"]["id"].clone());
        } else {
            accept(&tx, p)?
        }
    }
    let response = json!({"deferred":deferred,"data":records(&tx)?,"prints":rows(&tx,"SELECT job FROM prints ORDER BY rowid")?,"paid":rows(&tx,"SELECT json_array(identity,job) FROM settled")?});
    tx.commit()?;
    Ok(response)
}

pub fn receive(db: &mut Connection, req: &Value, response: &Value, dir: &Path) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let now = request(&tx)?;
    if now["patch"] != req["patch"] || now["jobs"] != req["jobs"] {
        return Err("Inventory changed during sync. Retry.".into());
    }
    if req["first"] == true || req["choice"] == "host" {
        backup(dir, &load(&tx)?)?;
    }
    install(&tx, &response["data"])?;
    tx.execute("DELETE FROM prints", [])?;
    for j in response["prints"].as_array().ok_or("Missing history")? {
        tx.execute(
            "INSERT INTO prints VALUES(?,?)",
            params![j["id"].as_str(), j.to_string()],
        )?;
    }
    for row in response["paid"].as_array().ok_or("Missing receipts")? {
        tx.execute(
            "INSERT OR IGNORE INTO settled VALUES(?,?)",
            params![row[0].as_str(), row[1].as_str()],
        )?;
    }
    let deferred = response["deferred"]
        .as_array()
        .ok_or("Missing acknowledgement")?;
    for p in req["jobs"].as_array().ok_or("Missing observations")? {
        if deferred.contains(&p["job"]["id"]) {
            let mut job = p["job"].clone();
            if p["lines"].as_array().is_some_and(|l| !l.is_empty()) {
                job["status"] = json!("queued");
            }
            tx.execute(
                "INSERT OR REPLACE INTO prints VALUES(?,?)",
                params![job["id"].as_str(), job.to_string()],
            )?;
        } else {
            tx.execute("DELETE FROM outbox WHERE id=?", [p["job"]["id"].as_str()])?;
        }
    }
    tx.execute("DELETE FROM prints WHERE rowid NOT IN (SELECT rowid FROM prints ORDER BY rowid DESC LIMIT 15)",[])?;
    set(&tx, "base", &response["data"].to_string())?;
    set(&tx, "role", "client")?;
    tx.commit()?;
    Ok(())
}

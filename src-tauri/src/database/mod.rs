pub mod shared;
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Prefs {
    currency: String,
    dark: bool,
    list: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Spool {
    id: String,
    name: String,
    brand: String,
    material: String,
    color: String,
    capacity: i64,
    remaining: i64,
    cost: i64,
    plate: String,
    temps: [u16; 4],
    archived: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Entry {
    spool: String,
    delta: i64,
    balance: i64,
    recorded: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Library {
    format: u32,
    revision: i64,
    prefs: Prefs,
    spools: Vec<Spool>,
    history: Vec<Entry>,
    #[serde(default)]
    products: std::collections::BTreeMap<String, Spool>,
}
#[derive(Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum Change {
    Save(Spool),
    Batch {
        spools: Vec<Spool>,
        products: std::collections::BTreeMap<String, Spool>,
    },
    Delete(String),
    Settings(Prefs),
    Restore(Library),
}

pub fn open(dir: &Path) -> Result<Connection> {
    fs::create_dir_all(dir)?;
    let path = dir.join("ums.sqlite");
    let mut db = Connection::open(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(&path)?.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
    }
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > 3 {
        return Err("This library requires a newer UMS version.".into());
    }
    if version == 0 {
        if db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table'",
            [],
            |r| r.get::<_, i64>(0),
        )? > 0
        {
            return Err("Unrecognised SQLite file. No changes were made.".into());
        }
        let tx = db.transaction()?;
        tx.execute_batch(include_str!("../../migrations/001.sql"))?;
        tx.commit()?;
    }
    if version < 2 {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if version == 1 && tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 1 {
            backup(dir, &load(&tx)?)?;
        }
        tx.execute_batch(include_str!("../../migrations/002.sql"))?;
        tx.commit()?;
    }
    if version < 3 {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 3 {
            tx.execute_batch(include_str!("../../migrations/003.sql"))?;
            for row in tx
                .prepare("SELECT job FROM prints")?
                .query_map([], |r| r.get::<_, String>(0))?
            {
                let job: serde_json::Value = serde_json::from_str(&row?)?;
                if matches!(job["status"].as_str(), Some("manual" | "deducted")) {
                    shared::remember(&tx, &job)?;
                }
            }
        }
        tx.commit()?;
    }
    Ok(db)
}

pub fn load(db: &Connection) -> Result<Library> {
    let (revision, json): (i64, String) =
        db.query_row("SELECT revision,prefs FROM settings WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let mut spools = vec![];
    let mut stmt = db.prepare("SELECT details FROM spools ORDER BY rowid DESC")?;
    for item in stmt.query_map([], |r| r.get::<_, String>(0))? {
        spools.push(serde_json::from_str(&item?)?);
    }
    let history = db
        .prepare("SELECT spool,delta,balance,recorded FROM filament_transactions ORDER BY rowid")?
        .query_map([], |r| {
            Ok(Entry {
                spool: r.get(0)?,
                delta: r.get(1)?,
                balance: r.get(2)?,
                recorded: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Library {
        format: 1,
        revision,
        prefs: serde_json::from_str(&json)?,
        spools,
        history,
        products: if db.table_exists(None, "products")? {
            shared::products(db)?
        } else {
            Default::default()
        },
    })
}

fn validate(lib: &Library) -> Result<()> {
    if lib.format != 1
        || !["GBP", "USD", "EUR", "CAD", "AUD", "JPY"].contains(&lib.prefs.currency.as_str())
    {
        return Err("Unknown backup format or currency.".into());
    }
    let mut names = HashSet::new();
    let mut balances = std::collections::HashMap::new();
    for s in &lib.spools {
        if [&s.name, &s.id, &s.material, &s.brand]
            .iter()
            .any(|v| v.trim().is_empty() || v.len() > 512)
            || !names.insert(s.name.trim().to_lowercase())
            || balances.insert(&s.id, 0i64).is_some()
            || !(1..=1_000_000_000).contains(&s.capacity)
            || !(0..=s.capacity).contains(&s.remaining)
            || !(0..=100_000_000_000).contains(&s.cost)
            || (s.archived && s.remaining != 0)
            || !["Textured PEI", "Default plate"].contains(&s.plate.as_str())
            || s.temps.chunks(2).any(|p| p[0] > p[1] || p[1] > 500)
            || !s.color.starts_with('#')
            || s.color.len() != 7
            || !s.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid spool details, duplicate name or invalid quantity.".into());
        }
    }
    for h in &lib.history {
        let prev = balances
            .get_mut(&h.spool)
            .ok_or("History references a missing spool.")?;
        if !(0..=1_000_000_000).contains(&h.balance)
            || h.balance - *prev != h.delta
            || !(0..=8_640_000_000_000_000).contains(&h.recorded)
        {
            return Err("Invalid weight history.".into());
        }
        *prev = h.balance;
    }
    if lib.spools.iter().any(|s| balances[&s.id] != s.remaining) {
        return Err("History does not match remaining weight.".into());
    }
    Ok(())
}

pub fn backup(dir: &Path, lib: &Library) -> Result<String> {
    let dest = dir.join("backups");
    fs::create_dir_all(&dest)?;
    let path = dest.join(format!("UMS-{}-{}.json", lib.revision, Uuid::new_v4()));
    write_json(&path, lib)?;
    Ok(path.display().to_string())
}
pub fn write_json(path: &Path, lib: &Library) -> Result<()> {
    use std::io::Write;
    if path.extension().and_then(|s| s.to_str()) != Some("json") {
        return Err("Select a .json file.".into());
    }
    let tmp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut file = fs::File::create_new(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(lib)?)?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn put(db: &Connection, s: &Spool) -> Result<()> {
    if s.archived {
        db.execute("DELETE FROM feeds WHERE spool=?1", [&s.id])?;
    }
    db.execute(
        "INSERT INTO spools VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET details=excluded.details",
        params![s.id, serde_json::to_string(s)?],
    )?;
    Ok(())
}
fn record(db: &Connection, h: &Entry) -> Result<()> {
    db.execute(
        "INSERT INTO filament_transactions VALUES(?1,?2,?3,?4)",
        params![h.spool, h.delta, h.balance, h.recorded],
    )?;
    Ok(())
}
pub fn apply(db: &mut Connection, dir: &Path, revision: i64, change: Change) -> Result<Library> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let old = load(&tx)?;
    if revision != old.revision {
        return Err("Library changed elsewhere. Reopen UMS before editing.".into());
    }
    let prefs = match change {
        Change::Restore(incoming) => {
            if shared::get(&tx, "role")?.is_some() {
                return Err("Unpair before replacing a shared library.".into());
            }
            validate(&incoming)?;
            tx.execute("DELETE FROM products", [])?;
            shared::save_products(&tx, &incoming.products)?;
            backup(dir, &old)?;
            tx.execute("DELETE FROM active_jobs", [])?;
            // An outstanding Cloud retry must never debit a newly restored inventory.
            tx.execute("UPDATE prints SET job=json_set(job,'$.review',json('true')) WHERE json_extract(job,'$.status')='pending'",[])?;
            tx.execute("DELETE FROM spools", [])?;
            for s in incoming.spools.iter().rev() {
                put(&tx, s)?;
            }
            for h in &incoming.history {
                record(&tx, h)?;
            }
            incoming.prefs
        }
        Change::Batch { spools, products } => {
            if spools.is_empty() || spools.len() > 500 {
                return Err("Add between 1 and 500 spools.".into());
            }
            for s in spools {
                if s.archived {
                    return Err("Cannot add an archived spool.".into());
                }
                tx.execute(
                    "INSERT INTO spools VALUES(?1,?2)",
                    params![s.id, serde_json::to_string(&s)?],
                )?;
                record(
                    &tx,
                    &Entry {
                        spool: s.id,
                        delta: s.remaining,
                        balance: s.remaining,
                        recorded: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64,
                    },
                )?;
            }
            shared::save_products(&tx, &products)?;
            old.prefs
        }
        Change::Save(s) => {
            let previous = old.spools.iter().find(|x| x.id == s.id);
            put(&tx, &s)?;
            if previous.map(|x| x.remaining) != Some(s.remaining) {
                let delta = s
                    .remaining
                    .checked_sub(previous.map_or(0, |x| x.remaining))
                    .ok_or("Invalid weight.")?;
                record(
                    &tx,
                    &Entry {
                        spool: s.id,
                        delta,
                        balance: s.remaining,
                        recorded: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64,
                    },
                )?;
            }
            old.prefs
        }
        Change::Settings(p) => p,
        Change::Delete(id) => {
            if tx.execute("DELETE FROM spools WHERE id=?1", [id])? != 1 {
                return Err("Spool not found.".into());
            }
            old.prefs
        }
    };
    tx.execute(
        "UPDATE settings SET revision=revision+1,prefs=?1",
        [serde_json::to_string(&prefs)?],
    )?;
    let new = load(&tx)?;
    validate(&new)?;
    tx.commit()?;
    Ok(new)
}
#[cfg(test)]
mod tests;

// The caller holds the same SQLite transaction for the print and all its spools.
pub fn deduct(db: &Connection, lines: &[(String, i64)]) -> Result<serde_json::Value> {
    let mut receipt = vec![];
    for (id, mg) in lines {
        let raw: String =
            db.query_row("SELECT details FROM spools WHERE id=?1", [id], |r| r.get(0))?;
        let mut spool: Spool = serde_json::from_str(&raw)?;
        if spool.archived || *mg <= 0 || *mg > 1_000_000_000 {
            return Err("Check the weight and selected spool.".into());
        }
        let used = spool.remaining.min(*mg);
        spool.remaining -= used;
        put(db, &spool)?;
        record(
            db,
            &Entry {
                spool: id.clone(),
                delta: -used,
                balance: spool.remaining,
                recorded: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64,
            },
        )?;
        receipt.push(serde_json::json!({"name":spool.name,"requested":mg,"used":used}));
    }
    if receipt.is_empty() {
        return Err("Enter at least one weight.".into());
    }
    db.execute("UPDATE settings SET revision=revision+1", [])?;
    Ok(serde_json::Value::Array(receipt))
}

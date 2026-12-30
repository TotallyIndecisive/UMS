use super::*;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub fn feeds(db: &Connection, serial: &str) -> Result<Value> {
    let mut links = json!({});
    let mut stmt = db.prepare("SELECT slot,spool FROM feeds WHERE serial=?1")?;
    let mut rows = stmt.query([serial])?;
    while let Some(row) = rows.next()? {
        links[row.get::<_, String>(0)?] = json!(row.get::<_, String>(1)?)
    }
    Ok(links)
}
pub fn history(db: &Connection) -> Result<Vec<Value>> {
    let mut stmt = db.prepare("SELECT job FROM prints ORDER BY rowid DESC LIMIT 15")?;
    let mut rows = stmt.query([])?;
    let mut list = vec![];
    while let Some(row) = rows.next()? {
        list.push(serde_json::from_str(&row.get::<_, String>(0)?)?)
    }
    Ok(list)
}
fn signature(s: &Value) -> String {
    if let Some(t) = num(&s["task"]).filter(|t| *t > 0) {
        format!("cloud-{t}")
    } else if let Some(t) = num(&s["start"]).filter(|t| *t > 0) {
        format!("start-{t}")
    } else if let Some(t) = num(&s["lan"]).filter(|t| *t > 0) {
        format!("lan-{t}")
    } else {
        String::new()
    }
}
pub fn observe(db: &mut Connection, d: &Profile, s: &Value) -> Result<Option<Value>> {
    let state = text(&s["state"]);
    let active = matches!(state.as_str(), "PREPARE" | "SLICING" | "RUNNING" | "PAUSE");
    if !active && !matches!(state.as_str(), "FINISH" | "FAILED" | "CANCELLED" | "IDLE") {
        return Ok(None);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let serial = &d.serial;
    let previous: Option<String> = tx
        .query_row(
            "SELECT job FROM active_jobs WHERE serial=?1",
            [serial],
            |r| r.get(0),
        )
        .optional()?;
    let sig = signature(s);
    let mut job = previous
        .as_deref()
        .map(serde_json::from_str::<Value>)
        .transpose()?
        .unwrap_or(Value::Null);
    let old = text(&job["signature"]);
    let changed = !old.is_empty()
        && !sig.is_empty()
        && old != sig
        && old.split('-').next() == sig.split('-').next();
    if active {
        if !sig.is_empty()
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM last_completed WHERE serial=?1 AND signature=?2)",
                params![serial, sig],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Ok(None);
        }
        let slots = feeds(&tx, serial)?;
        if job.is_null() || changed {
            job = json!({"id":uuid::Uuid::new_v4().to_string(),"serial":serial,"printer":d.name,"feeds":slots,"started":now(),"model":d.model,"mode":d.mode});
        }
        if slots != job["feeds"] {
            job["review"] = json!(true)
        }
        if !job["units"].is_null() && !s["units"].is_null() && job["units"] != s["units"] {
            job["review"] = json!(true)
        }
        if !job["mapping"].is_null() && !s["mapping"].is_null() && job["mapping"] != s["mapping"] {
            job["review"] = json!(true)
        }
        if !sig.is_empty() {
            job["signature"] = json!(sig)
        }
        for key in [
            "task", "lan", "file", "title", "plate", "start", "units", "mapping",
        ] {
            if !s[key].is_null() && s[key] != "" {
                job[key] = s[key].clone()
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO active_jobs VALUES(?1,?2)",
            params![serial, job.to_string()],
        )?;
    } else if !job.is_null() {
        tx.execute("DELETE FROM active_jobs WHERE serial=?1", [serial])?;
        job["ended"] = json!(now());
        job["status"] = json!(if state == "FINISH" && !changed {
            "pending"
        } else {
            "stopped"
        });
        if job["title"].is_null() {
            job["title"] = job["file"].clone()
        }
        if signature(&job).is_empty() && database::shared::get(&tx, "role")?.is_some() {
            job["review"] = json!(true);
        }
        if database::shared::paid(&tx, &job)? {
            database::shared::remember(&tx, &job)?;
            tx.commit()?;
            return Ok(None);
        }
        if database::shared::follower(&tx)? {
            database::shared::queue(&tx, &job, &[], false)?;
        }
        tx.execute(
            "INSERT INTO prints VALUES(?1,?2)",
            params![text(&job["id"]), job.to_string()],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO last_completed VALUES(?1,?2)",
            params![serial, if sig.is_empty() { old } else { sig }],
        )?;
        tx.execute("DELETE FROM prints WHERE rowid NOT IN (SELECT rowid FROM prints ORDER BY rowid DESC LIMIT 15)",[])?;
        tx.commit()?;
        return Ok(Some(job));
    }
    tx.commit()?;
    Ok(None)
}

pub fn settle(db: &mut Connection, id: &str, lines: &[(String, i64)], manual: bool) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let raw: String = tx.query_row("SELECT job FROM prints WHERE id=?1", [id], |r| r.get(0))?;
    let mut job: Value = serde_json::from_str(&raw)?;
    if job["status"] != "pending" {
        return Err("Print already resolved.".into());
    }
    if !manual && job["review"] == true {
        return Err("Confirm this job manually.".into());
    }
    if database::shared::paid(&tx, &job)? {
        return Err("Already deducted on this library.".into());
    }
    if database::shared::follower(&tx)? {
        database::shared::queue(&tx, &job, lines, manual)?;
        job["status"] = json!("queued");
        tx.execute(
            "UPDATE prints SET job=?1 WHERE id=?2",
            params![job.to_string(), id],
        )?;
        tx.commit()?;
        return Ok(());
    }
    job["receipt"] = database::deduct(&tx, lines)?;
    job["status"] = json!(if manual { "manual" } else { "deducted" });
    database::shared::remember(&tx, &job)?;
    tx.execute(
        "UPDATE prints SET job=?1 WHERE id=?2",
        params![job.to_string(), id],
    )?;
    tx.commit()?;
    Ok(())
}
fn mg(v: &Value) -> Option<i64> {
    let grams = text(v).parse::<f64>().ok()?;
    (grams.is_finite() && grams > 0.0 && grams <= 1e6).then_some((grams * 1000.).round() as i64)
}
fn single(job: &Value) -> Option<String> {
    if num(&job["units"]).unwrap_or(0) == 0 && job["model"] == "A1 mini" {
        return Some("ext".into());
    }
    let routes = array(&job["mapping"]);
    if routes.len() == 1 {
        return routes[0].as_str().map(String::from);
    }
    None
}
type Usage = Vec<(String, i64)>;
pub fn cloud(job: &Value, data: &Value) -> Option<Usage> {
    let tasks = data.get("hits").or_else(|| data.get("tasks"))?.as_array()?;
    let mut matches = tasks.iter().filter(|t| {
        if t["deviceId"] != job["serial"] || num(&t["status"]) != Some(2) {
            return false;
        }
        if let Some(id) = num(&job["task"]).filter(|v| *v > 0) {
            return Some(id) == num(&t["id"]);
        }
        let Ok(date) = time::OffsetDateTime::parse(
            t["startTime"].as_str().unwrap_or(""),
            &time::format_description::well_known::Rfc3339,
        ) else {
            return false;
        };
        let start = num(&job["start"])
            .filter(|v| *v > 0)
            .unwrap_or_else(|| num(&job["started"]).unwrap_or(0) / 1000);
        !text(&job["title"]).is_empty()
            && t["title"] == job["title"]
            && date.unix_timestamp().abs_diff(start as i64) < 120
    });
    let t = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let mut out = vec![];
    for m in array(&t["amsDetailMapping"]) {
        if text(&m["weight"]).parse::<f64>().ok()? == 0.0 {
            continue;
        }
        let amount = mg(&m["weight"])?;
        let slot = match (num(&m["ams"]), num(&m["amsId"]), num(&m["slotId"])) {
            (Some(254 | 255), _, _) if job["model"] == "A1 mini" => "ext".into(),
            (Some(254 | 255), _, _) => {
                let mut keys = array(&job["mapping"])
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| s.starts_with("ext"));
                let key = keys.next()?;
                if keys.any(|s| s != key) {
                    return None;
                }
                key.to_owned()
            }
            (_, Some(unit @ 0..=3), Some(slot @ 0..=3)) => format!("a{}", unit * 4 + slot),
            (Some(index @ 0..=15), _, _) => format!("a{index}"),
            _ => single(job)?,
        };
        out.push((job["feeds"][slot].as_str()?.to_string(), amount));
    }
    if out.is_empty() {
        out.push((
            job["feeds"][single(job)?].as_str()?.into(),
            mg(&t["weight"])?,
        ))
    }
    if let Some(total) = mg(&t["weight"]) {
        if (out.iter().map(|r| r.1).sum::<i64>() - total).abs() > 100 {
            return None;
        }
    }
    Some(out)
}
pub fn sliced(job: &Value, xml: &str) -> Option<Usage> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let plates: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("plate"))
        .collect();
    let selected = ["file", "plate"].iter().find_map(|k| {
        job[*k]
            .as_str()?
            .split_once("plate_")?
            .1
            .split('.')
            .next()?
            .parse::<usize>()
            .ok()
    });
    let plate = if plates.len() == 1 {
        plates[0]
    } else {
        *plates.iter().find(|p| {
            p.children().any(|m| {
                m.attribute("key") == Some("index")
                    && m.attribute("value").and_then(|x| x.parse::<usize>().ok()) == selected
                    && selected.is_some()
            })
        })?
    };
    let mut lines = vec![];
    for f in plate.children().filter(|n| n.has_tag_name("filament")) {
        let weight = f.attribute("used_g")?;
        if weight.parse::<f64>().ok()? == 0. {
            continue;
        }
        let tool = f.attribute("id")?.parse::<usize>().ok()?.checked_sub(1)?;
        lines.push((tool, mg(&json!(weight))?));
    }
    if lines.is_empty() {
        return None;
    }
    let mut out = vec![];
    for (tool, amount) in &lines {
        let key = if lines.len() == 1
            && job["model"] == "A1 mini"
            && num(&job["units"]).unwrap_or(0) == 0
        {
            "ext".into()
        } else {
            job["mapping"][*tool]
                .as_str()
                .map(str::to_owned)
                .or_else(|| if lines.len() == 1 { single(job) } else { None })?
        };
        out.push((job["feeds"][key].as_str()?.into(), *amount))
    }
    Some(out)
}

use super::*;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Camera {
    pub id: String,
    name: String,
    model: String,
    pub ip: String,
    pub user: String,
    pub password: String,
    pub standard: bool,
}

pub(super) fn list(profile: &Profile) -> Vec<Value> {
    profile.cameras.iter().map(|c|json!({"id":c.id,"name":c.name,"model":c.model,"ip":c.ip,"user":c.user,"standard":c.standard})).collect()
}

#[cfg(any(test, not(target_os = "android")))]
fn unique(names: &[String], requested: &str) -> String {
    let mut name = requested.trim().to_string();
    if name.is_empty() {
        name = "cam".into()
    }
    let stem = name
        .rsplit_once('[')
        .filter(|(_, suffix)| {
            suffix
                .strip_suffix(']')
                .is_some_and(|s| s.parse::<u32>().is_ok())
        })
        .map_or(name.as_str(), |(prefix, _)| prefix)
        .to_owned();
    let mut index = 2;
    while names.contains(&name.to_lowercase()) {
        name = format!("{stem}[{index}]");
        index += 1;
    }
    name
}

#[cfg(not(target_os = "android"))]
pub(super) fn update(
    dir: &Path,
    workers: &mut [Worker],
    serial: &str,
    arg: Value,
    remove: bool,
) -> Result<()> {
    let index = workers
        .iter()
        .position(|w| w.profile.serial == serial && w.profile.model == "A1 mini")
        .ok_or("Choose an A1 mini.")?;
    let mut profiles: Vec<_> = workers.iter().map(|w| w.profile.clone()).collect();
    let id = text(&arg["id"]);
    let names = profiles
        .iter()
        .flat_map(|d| d.cameras.iter())
        .filter(|c| c.id != id)
        .map(|c| c.name.to_lowercase())
        .collect::<Vec<_>>();
    let list = &mut profiles[index].cameras;
    let pos = list.iter().position(|c| c.id == id);
    if remove {
        list.remove(pos.ok_or("Camera no longer available.")?);
    } else {
        let mut c: Camera = serde_json::from_value(arg).map_err(|_| "Invalid camera details.")?;
        if let Some(i) = pos {
            if c.password.is_empty() {
                c.password = list[i].password.clone()
            }
        } else if !id.is_empty() {
            return Err("Camera no longer available.".into());
        } else {
            c.id = uuid::Uuid::new_v4().to_string()
        }
        c.name = unique(&names, &c.name);
        c.user = c.user.trim().into();
        if !matches!(c.model.as_str(), "C100" | "C110" | "C111")
            || !private(&c.ip)
            || c.password.is_empty()
            || c.user.is_empty()
        {
            return Err(
                "Enter a private IPv4 address and the Tapo Camera Account credentials.".into(),
            );
        }
        if let Some(i) = pos {
            list[i] = c
        } else {
            list.push(c)
        }
    }
    store(dir, &profiles)?;
    workers[index].profile.cameras = std::mem::take(&mut profiles[index].cameras);
    Ok(())
}

pub(super) fn private(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|a| a.is_private())
}

#[test]
fn camera_names() {
    let names = vec!["cam".into(), "cam[2]".into()];
    assert_eq!(unique(&[], " "), "cam");
    assert_eq!(unique(&names, ""), "cam[3]");
    assert_eq!(unique(&names, "Cam[2]"), "Cam[3]");
}

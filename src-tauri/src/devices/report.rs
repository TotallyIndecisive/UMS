use super::*;
pub fn slot(v: &Value) -> Option<String> {
    let code = num(v)?;
    match (code >> 8, code & 255) {
        (0..=3, 0..=3) => Some(format!("a{}", (code >> 8) * 4 + (code & 255))),
        (255, 0..=254) => Some("ext".into()),
        (254, 0..=254) => Some("ext2".into()),
        _ => None,
    }
}
fn mask(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| u64::from_str_radix(v.as_str()?, 16).ok())
}
fn tray(s: &mut Value, key: &str, t: &Value) {
    if let Some(material) = t["tray_type"].as_str() {
        s["trays"][key]["material"] = json!(material)
    }
    if let Some(color) = t["tray_color"].as_str() {
        s["trays"][key]["color"] = json!(color.chars().take(6).collect::<String>())
    }
}
pub fn merge(s: &mut Value, p: &Value) {
    if let Some(v) = num(&p["ams_status"]) {
        s["amsBusy"] = json!(!matches!(v >> 8, 0 | 3));
    }
    if let Some(v) = num(&p["ams"]["tray_now"]) {
        s["trayNow"] = json!(v);
    }
    if let Some(v) = num(&p["print_error"]) {
        s["printError"] = json!(v);
    }
    if let Some(url) = p["ipcam"]["rtsp_url"].as_str() {
        s["videoDisabled"] = json!(matches!(url, "disable" | "disabled"));
        if let Ok(addr) = tauri::Url::parse(url) {
            if let Some(ip) = addr
                .host_str()
                .filter(|ip| addr.scheme() == "rtsps" && cameras::private(ip))
            {
                s["localIp"] = json!(ip)
            }
        }
    }
    for entry in array(&p["net"]["info"]) {
        if let Some(n) = num(&entry["ip"]).and_then(|n| u32::try_from(n).ok()) {
            let ip = std::net::Ipv4Addr::from(n.to_le_bytes());
            if ip.is_private() {
                s["localIp"] = json!(ip.to_string());
                break;
            }
        }
    }
    if let Some(v) = num(&p["hw_switch_state"]) {
        s["filamentPresent"] = json!(v & 1 != 0)
    }
    if p["vir_slot"].is_array()
        && array(&p["vir_slot"])
            .iter()
            .any(|t| num(&t["id"]) == Some(254))
    {
        s["external2"] = json!(true)
    }
    // Never inherit a finished job's mapping when the next report is partial.
    if matches!(
        p["gcode_state"].as_str(),
        Some("RUNNING" | "PREPARE" | "SLICING" | "PAUSE")
    ) && matches!(
        s["state"].as_str(),
        Some("FINISH" | "IDLE" | "FAILED" | "CANCELLED")
    ) {
        for key in [
            "task", "start", "lan", "file", "title", "mapping", "plate", "layer", "layers",
            "percent", "minutes",
        ] {
            s[key] = Value::Null
        }
    }
    for (a, b) in [
        ("gcode_state", "state"),
        ("mc_percent", "percent"),
        ("mc_remaining_time", "minutes"),
        ("layer_num", "layer"),
        ("total_layer_num", "layers"),
        ("wifi_signal", "wifi"),
        ("nozzle_temper", "nozzle"),
        ("nozzle_target_temper", "target"),
        ("bed_temper", "bed"),
        ("bed_target_temper", "bedTarget"),
        ("subtask_name", "title"),
        ("gcode_file", "file"),
        ("gcode_start_time", "start"),
        ("subtask_id", "task"),
        ("lan_task_id", "lan"),
        ("param", "plate"),
    ] {
        if !p[a].is_null() {
            s[b] = p[a].clone()
        }
    }
    let bed = &p["device"]["bed"];
    if let Some(t) = num(&bed["info"]["temp"]).or_else(|| num(&bed["temp"])) {
        s["bed"] = json!(t & 65535);
        s["bedTarget"] = json!(t >> 16)
    }
    for h in array(&p["device"]["extruder"]["info"]) {
        let name = match num(&h["id"]) {
            Some(0) => "right",
            Some(1) => "left",
            _ => continue,
        };
        if let Some(t) = num(&h["temp"]) {
            if t & 65535 <= 500 {
                s[name]["temp"] = json!(t & 65535)
            }
            if t >> 16 <= 500 {
                s[name]["target"] = json!(t >> 16)
            }
        }
        if !h["snow"].is_null() {
            s[name]["empty"] = json!(matches!(num(&h["snow"]), Some(255 | 65535)));
            s[name]["slot"] = json!(slot(&h["snow"]))
        }
    }
    if p["mapping"].is_array() && !array(&p["mapping"]).is_empty() {
        s["mapping"] = json!(array(&p["mapping"]).iter().map(slot).collect::<Vec<_>>())
    }
    let ams = &p["ams"];
    if let Some(bits) = mask(&ams["ams_exist_bits"]) {
        s["units"] = json!(bits & 15)
    }
    for unit in array(&ams["ams"]) {
        let Some(id @ 0..=3) = num(&unit["id"]) else {
            continue;
        };
        if ams["ams_exist_bits"].is_null() {
            s["units"] = json!(num(&s["units"]).unwrap_or(0) | (1 << id))
        }
        if let Some(info) = mask(&unit["info"]) {
            s["models"][id.to_string()] = json!(if info & 15 == 3 { "AMS 2 Pro" } else { "AMS" })
        }
        for t in array(&unit["tray"]) {
            if let Some(index @ 0..=3) = num(&t["id"]) {
                let key = format!("a{}", id * 4 + index);
                tray(s, &key, t);
                s["trays"][&key]["reported"] = json!(true);
                if let Some(tag) = t["tag_uid"].as_str() {
                    s["trays"][&key]["rfid"] = json!(tag.chars().any(|c| c != '0'))
                }
            }
        }
    }
    if let Some(bits) = mask(&ams["tray_reading_bits"]) {
        for i in 0..16 {
            s["trays"][format!("a{i}")]["reading"] = json!(bits & (1 << i) != 0)
        }
    }
    if let Some(bits) = mask(&ams["tray_exist_bits"]) {
        for i in 0..16 {
            if bits & (1 << i) == 0 {
                s["trays"][format!("a{i}")] = json!({"empty":true})
            } else {
                s["trays"][format!("a{i}")]["empty"] = json!(false)
            }
        }
    }
    for t in array(&p["vir_slot"]) {
        match num(&t["id"]) {
            Some(255) => tray(s, "ext", t),
            Some(254) => tray(s, "ext2", t),
            _ => (),
        }
    }
    tray(s, "ext", &p["vt_tray"]);
}

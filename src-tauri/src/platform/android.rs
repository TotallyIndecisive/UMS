use serde_json::{json, Value};
use std::sync::OnceLock;
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    Wry,
};
static NATIVE: OnceLock<PluginHandle<Wry>> = OnceLock::new();

pub fn init() -> TauriPlugin<Wry> {
    Builder::new("printer-native")
        .setup(|_, api| {
            let handle =
                api.register_android_plugin("com.totallyindecisive.ums", "PrinterPlugin")?;
            NATIVE
                .set(handle)
                .map_err(|_| "Printer bridge already initialized")?;
            Ok(())
        })
        .build()
}
pub(crate) fn call(name: &str, args: Value) -> Option<String> {
    let result: Value = NATIVE.get()?.run_mobile_plugin(name, args).ok()?;
    Some(result["data"].as_str()?.to_owned())
}

pub fn profile(data: Vec<u8>, encrypt: bool) -> crate::database::Result<Vec<u8>> {
    let result = call(
        "profile",
        json!({"data":String::from_utf8(data)?,"encrypt":encrypt}),
    )
    .ok_or("Android could not access saved printer profiles.")?;
    Ok(result.into_bytes())
}

pub fn slice(host: &str, code: &str, paths: Vec<String>) -> Option<String> {
    if !host.parse::<std::net::Ipv4Addr>().ok()?.is_private() {
        return None;
    }
    call("slice", json!({"host":host,"code":code,"paths":paths}))
}

pub fn preview(host: &str, code: &str, paths: Vec<String>) -> Option<Vec<u8>> {
    if !host.parse::<std::net::Ipv4Addr>().ok()?.is_private() {
        return None;
    }
    let path = call(
        "slice",
        json!({"host":host,"code":code,"paths":paths,"preview":true}),
    )?;
    let bytes = std::fs::read(&path);
    let _ = std::fs::remove_file(path);
    bytes.ok()
}

#[tauri::command]
pub async fn viewer_fullscreen(enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || call("fullscreen", json!({"enabled":enabled})))
        .await
        .map_err(|e| e.to_string())?
        .map(|_| ())
        .ok_or_else(|| "Could not change orientation.".into())
}

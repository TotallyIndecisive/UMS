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
fn call(name: &str, args: Value) -> Option<String> {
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

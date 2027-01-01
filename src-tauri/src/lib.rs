mod database;
mod devices;
mod http;
mod platform;
mod sync;

use database::{Change, Library};
use std::path::PathBuf;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

fn location(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    #[cfg(all(not(target_os = "android"), debug_assertions, feature = "smoke"))]
    {
        return Ok(app.state::<PathBuf>().inner().clone());
    }
    #[cfg(not(all(not(target_os = "android"), debug_assertions, feature = "smoke")))]
    app.path().app_data_dir().map_err(|e| e.to_string())
}

// No URL or user data is accepted from the webview.
#[tauri::command]
async fn open_kofi() -> Result<(), String> {
    #[cfg(target_os = "android")]
    return platform::android::call("openKofi", serde_json::json!({}))
        .map(|_| ())
        .ok_or_else(|| "Could not open Ko-fi.".into());
    #[cfg(target_os = "macos")]
    return std::process::Command::new("/usr/bin/open")
        .arg("https://ko-fi.com/totallyindecisive#payment-widget")
        .status()
        .map_err(|e| e.to_string())?
        .success()
        .then_some(())
        .ok_or_else(|| "Could not open Ko-fi.".into());
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    Err("Opening Ko-fi is unavailable on this platform.".into())
}

#[tauri::command]
fn library(app: tauri::AppHandle) -> Result<Library, String> {
    database::open(&location(&app)?)
        .and_then(|mut db| {
            let tx = db.transaction()?;
            database::load(&tx)
        })
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn change_library(app: tauri::AppHandle, revision: i64, change: Change) -> Result<Library, String> {
    let dir = location(&app)?;
    database::open(&dir)
        .and_then(|mut db| database::apply(&mut db, &dir, revision, change))
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn export_library(app: tauri::AppHandle, automatic: bool) -> Result<Option<String>, String> {
    let dir = location(&app)?;
    let data = library(app.clone())?;
    if automatic {
        return database::backup(&dir, &data)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    let file = app
        .dialog()
        .file()
        .add_filter("UMS backup", &["json"])
        .set_file_name("UMS-library.json")
        .blocking_save_file();
    let Some(file) = file else { return Ok(None) };
    #[cfg(target_os = "android")]
    {
        use tauri_plugin_fs::{FsExt, OpenOptions};
        let mut options = OpenOptions::new();
        options.write(true).truncate(true);
        let output = app.fs().open(file, options).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(output, &data).map_err(|e| e.to_string())?;
        Ok(Some("the selected document".into()))
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = file.into_path().map_err(|e| e.to_string())?;
        database::write_json(&path, &data).map_err(|e| e.to_string())?;
        Ok(Some(path.display().to_string()))
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn import_json(app: tauri::AppHandle, latest: bool) -> Result<Option<String>, String> {
    use std::io::Read;
    use tauri_plugin_fs::{FsExt, OpenOptions};
    let input = if latest {
        let dir = location(&app)?.join("backups");
        let missing = "No local backup yet.";
        if !dir.exists() {
            return Err(missing.into());
        }
        let path = std::fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
            .ok_or(missing)?
            .path();
        std::fs::File::open(path).map_err(|e| e.to_string())?
    } else {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let mut options = OpenOptions::new();
        options.read(true);
        app.fs().open(file, options).map_err(|e| e.to_string())?
    };
    let mut json = String::new();
    let limit = 32 * 1024 * 1024;
    input
        .take(limit + 1)
        .read_to_string(&mut json)
        .map_err(|e| e.to_string())?;
    if json.len() as u64 > limit {
        return Err("Choose a JSON file under 32 MiB.".into());
    }
    Ok(Some(json))
}

#[cfg(all(not(target_os = "android"), debug_assertions, feature = "smoke"))]
#[tauri::command]
fn finish_smoke(app: tauri::AppHandle, error: String) {
    if error.is_empty() {
        println!("Native inventory, camera persistence and model preview passed")
    } else {
        eprintln!("{error}")
    }
    let _ = std::fs::remove_dir_all(app.state::<PathBuf>().inner());
    app.exit(if error.is_empty() { 0 } else { 1 })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    let builder = tauri::Builder::default()
        .manage(devices::Fleet::default())
        .manage(devices::media::Viewer::default())
        .plugin(platform::android::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            devices::printers,
            devices::media::start_camera,
            devices::media::camera_frame,
            devices::media::stop_camera,
            devices::media::preview,
            platform::android::viewer_fullscreen,
            open_kofi,
            library,
            sync::library_sync,
            change_library,
            export_library,
            import_json
        ]);
    #[cfg(not(target_os = "android"))]
    let builder = tauri::Builder::default()
        .manage(devices::Fleet::default())
        .manage(devices::media::Viewer::default())
        .plugin(tauri_plugin_dialog::init());
    #[cfg(all(not(target_os = "android"), debug_assertions, feature = "smoke"))]
    let scratch = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    #[cfg(all(not(target_os = "android"), debug_assertions, feature = "smoke"))]
    let builder = builder
        .manage(scratch.clone())
        .setup(move |app| {
            std::fs::create_dir_all(&scratch)?;
            std::fs::write(scratch.join("printer-profiles.json"),br#"[{"name":"Test","serial":"TEST123456","model":"A1 mini","mode":"Cloud","uid":"1"}]"#)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(30));
                eprintln!("Native smoke test timed out");
                handle.exit(1)
            });
            Ok(())
        })
        .on_page_load(|view, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                view.eval(include_str!("../../tests/native.js")).unwrap()
            }
        })
        .invoke_handler(tauri::generate_handler![
            devices::printers,mac_release,devices::media::start_camera,devices::media::camera_frame,devices::media::stop_camera,devices::media::preview,
            open_kofi,
            library,
            sync::library_sync,
            change_library,
            export_library,
            finish_smoke
        ]);
    #[cfg(all(
        not(target_os = "android"),
        not(all(debug_assertions, feature = "smoke"))
    ))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        devices::printers,
        mac_release,
        open_kofi,
        devices::media::start_camera,
        devices::media::camera_frame,
        devices::media::stop_camera,
        devices::media::preview,
        library,
        sync::library_sync,
        change_library,
        export_library
    ]);
    builder
        .run(tauri::generate_context!())
        .expect("Failed to start UMS");
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn mac_release(open: Option<bool>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if open == Some(true) {
            platform::open_releases()?;
            return Ok(String::new());
        }
        let releases = http::json(
            "https://api.github.com/repos/TotallyIndecisive/UMS/releases?per_page=100",
            None,
        )
        .ok_or("Cannot reach GitHub Releases.")?;
        let list = releases.as_array().ok_or("Invalid release list.")?;
        Ok(list
            .iter()
            .filter_map(|r| {
                if r["draft"] != false
                    || r["prerelease"] != false
                    || !r["assets"]
                        .as_array()?
                        .iter()
                        .any(|a| a["name"].as_str().is_some_and(|n| n.ends_with(".dmg")))
                {
                    return None;
                }
                let v = r["tag_name"]
                    .as_str()?
                    .trim_start_matches("macos-")
                    .trim_start_matches("desktop-")
                    .strip_prefix('v')?;
                let parts: Vec<u32> = v
                    .split('.')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .ok()?;
                (parts.len() == 3).then_some((parts, v))
            })
            .max()
            .map(|(_, v)| v.to_string())
            .unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

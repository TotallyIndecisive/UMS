mod database;
mod devices;

use database::{Change, Library};
use std::path::PathBuf;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

fn location(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    #[cfg(all(debug_assertions, feature = "smoke"))]
    {
        return Ok(app.state::<PathBuf>().inner().clone());
    }
    #[cfg(not(all(debug_assertions, feature = "smoke")))]
    app.path().app_data_dir().map_err(|e| e.to_string())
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
    let path = file.into_path().map_err(|e| e.to_string())?;
    database::write_json(&path, &data).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

#[cfg(all(debug_assertions, feature = "smoke"))]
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

fn main() {
    let builder = tauri::Builder::default()
        .manage(devices::Fleet::default())
        .manage(devices::media::Viewer::default())
        .plugin(tauri_plugin_dialog::init());
    #[cfg(all(debug_assertions, feature = "smoke"))]
    let scratch = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    #[cfg(all(debug_assertions, feature = "smoke"))]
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
            library,
            change_library,
            export_library,
            finish_smoke
        ]);
    #[cfg(not(all(debug_assertions, feature = "smoke")))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        devices::printers,
        mac_release,
        devices::media::start_camera,
        devices::media::camera_frame,
        devices::media::stop_camera,
        devices::media::preview,
        library,
        change_library,
        export_library
    ]);
    builder
        .run(tauri::generate_context!())
        .expect("Failed to start UMS");
}

#[tauri::command]
async fn mac_release(open: Option<bool>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if open == Some(true) {
            std::process::Command::new("/usr/bin/open")
                .arg("https://github.com/TotallyIndecisive/UMS/releases")
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(String::new());
        }
        let output = std::process::Command::new("/usr/bin/curl")
            .args([
                "-q",
                "-fsS",
                "--max-time",
                "10",
                "-A",
                "UMS",
                "https://api.github.com/repos/TotallyIndecisive/UMS/releases?per_page=100",
            ])
            .output()
            .map_err(|e| e.to_string())?;
        let list: Vec<serde_json::Value> =
            serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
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

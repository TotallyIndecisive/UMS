// Keep native tools outside the database, device protocols and UI.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
pub fn printer_file(_: &str, _: &str) -> Option<Vec<u8>> {
    None
}
#[cfg(not(target_os = "macos"))]
pub fn video_decoder(_: &str) -> Result<std::process::Child, String> {
    Err("Video playback is unavailable on this platform.".into())
}
#[cfg(not(target_os = "macos"))]
pub fn open_releases() -> Result<(), String> {
    Err("Opening the releases page is unavailable on this platform.".into())
}

#[cfg(target_os = "android")]
pub mod android;
// Keep native tools outside the database, device protocols and UI.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn printer_file(_: &str, _: &str) -> Option<Vec<u8>> {
    None
}
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn video_decoder(_: &str) -> Result<std::process::Child, String> {
    Err("Video playback is unavailable on this platform.".into())
}
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn open_releases() -> Result<(), String> {
    Err("Opening the releases page is unavailable on this platform.".into())
}

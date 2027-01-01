# Changelog

## [0.1.0] - 2026-12-26

### Added

- Optional Ko-fi support button beside the theme switch on macOS and Android. The local icon opens the donation page in the system browser.

- Black spool on UMS yellow for macOS and Android launchers, a white spool in the app header and the shorter UMS label on Android.

- LAN load and unload controls for A1 mini and X2D on macOS and Android, with nozzle selection, progress, optional 5, 10 or 15 second auto-load and sensor-confirmed assignments. Standalone A1 mini printers now recognise removal during cooldown even when the tray number is stale and only temperatures keep updating.

- Optional encrypted Mac and Android library sync over local Wi-Fi, QR pairing, conflict handling and queued print reports.
- Mac-authorised print deductions with durable receipts independent of the recent print list.
- Offline product scanning, remembered barcodes, quantity entry, editable bulk drafts and order-total splitting.

- Android sliced print preview, A1 mini and X2D built-in cameras, per-printer Tapo camera settings and landscape fullscreen for models and video.

- Android Device tab with LAN and Cloud monitoring, encrypted profiles, usage review, print history and confirmed local filament updates for external spools and X2D AMS 2 Pro slots.
- Android preview of the local filament library with responsive touch controls, SQLite storage and JSON transfer.

- Shared Rust entry point, portable HTTPS and ZIP reading, and separate Mac integrations.
- Single release version with npm, Tauri, Cargo and Git tag checks.
- GitHub Actions verification, dry runs, release notes, DMG, ZIP, checksums and a Terminal installer.
- X2D AMS 2 Pro library selections update the selected tray over local MQTT, with confirmation and retry. Empty and RFID-managed positions are protected.
- External spool selections send material, colour and nozzle temperature settings to an idle A1 mini or X2D over LAN, with printer confirmation and manual retry.
- Standalone macOS filament library built with Tauri, Rust, SQLite, Svelte and TypeScript.
- Material groups, search, filters, grid and list views, dark mode and currency preferences.
- Spool creation, editing, duplication, colour selection, print temperature ranges and empty spool archiving.
- Weight history, remaining value and alerts at 20% capacity or below.
- Local backups, JSON export and restore, and inventory import from the previous Mac app.
- Per-printer LAN and Cloud monitoring, X2D dual temperatures and automatic AMS detection.
- Device-only spool assignments, automatic deductions, manual weight review and a shared 15-print history.
- Settings for printer connections, Bambu Cloud access, cameras, preferences, backups and Mac release checks.
- Interactive sliced model preview with layer tracking and local file fallback.
- Built-in video for A1 mini and X2D plus multiple named Tapo C100 series cameras per A1 mini.
- Isolated browser, database and native WebView tests.

### Known limits

- Apple Silicon macOS only. Update checks remain manual.
- Automatic deductions require confirmed source mappings and available print weights.
- Camera and automatic preview access require local connectivity. X2D and Tapo video require FFmpeg.
- The local Mac build is for testing and has not been notarised.

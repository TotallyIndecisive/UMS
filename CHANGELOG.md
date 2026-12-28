# Changelog

## [0.1.0] - 2026-12-26

### Added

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

- Automatic deductions require confirmed source mappings and available print weights.
- Camera and automatic preview access require local connectivity. X2D and Tapo video require FFmpeg.
- The local Mac build is for testing and has not been notarised.

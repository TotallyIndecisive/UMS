# Update My Spool

Update My Spool (UMS) is a planned macOS desktop application for tracking 3D printer filament, remaining spool weights and inventory value.

## Project status

This repository contains the initial project structure. There is no runnable application or installer yet. The first milestone is an offline filament library.

## Planned architecture

| Directory | Purpose |
| --- | --- |
| `src/` | Svelte and TypeScript interface, shared components and assets |
| `src-tauri/src/` | Rust application logic and macOS integration through Tauri |
| `src-tauri/migrations/` | SQLite schema changes |
| `src-tauri/icons/` | Application icons |
| `tests/` | Automated tests |
| `docs/` | Project documentation |
| `.github/workflows/` | Build and release automation |

## Local data

Keep credentials, printer configuration, personal libraries and backups out of version control. Use synthetic data for shared examples and tests.

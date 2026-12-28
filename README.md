# Update My Spool

UMS is a macOS app for tracking physical filament spools, remaining weight and inventory value.

[Changelog](CHANGELOG.md) · [Manual checks](docs/testing.md)

## Features

- Browse spools grouped by material in a grid or list. Search by brand, material or name.
- Add, duplicate and edit spools. Pick a colour, plate and temperature ranges.
- Track remaining weight, record adjustments and archive empty spools.
- Check the proportional value of the remaining material. Spools at or below 20% count as critically low.
- Export and restore a local library, or import inventory from the earlier Mac app.

- Monitor A1 mini and X2D devices independently through LAN or Bambu Cloud.
- Link physical feeds to library spools, record print usage and review the latest 15 prints across all printers.

## Connect a printer

Open **Device → Add device**. Choose a name, model and connection. Each printer runs its own status subscription while UMS is open, including when you switch tabs. Use **Connection settings** on the selected printer to replace credentials, change connection type or remove it.

- **LAN** uses the printer's local IPv4 address, serial number and access code. Enable the printer's local access and developer settings if required. Only use trusted local networks. LAN MQTT and FTPS accept self-signed printer certificates.
- **Cloud** uses a Bambu access token and account region. Choose **Find account printers** and select the device. Re-enter an expired token in Connection settings. The unofficial Bambu interface can change and Bambu's terms may restrict use. Cloud connections verify server certificates. UMS reads printer data and provides no printer controls.

UMS stores printer tokens, camera credentials and LAN access codes in an owner-only file called `printer-profiles.json` under its application data folder. The file is unencrypted. Removing a device deletes its saved profile. Never share that file.

### Device preview and video

The **3D model** tab reads the current sliced file over local FTPS and follows the reported layer. Drag to orbit, scroll to zoom or move the layer slider to inspect the toolpaths. Reset resumes following the printer. **Open file** accepts sliced .3mf and .gcode files up to 128 MiB for viewing only. Printer samples and some Cloud jobs do not expose the file. The viewer uses the print plate when reported and otherwise defaults to the first plate.

- Both built-in cameras require the same local network as the printer. Cloud status can work away from home. If automatic address discovery fails, enter the local IP in Connection settings.
- **A1 mini** uses the printer’s TLS camera service. Close other live viewers first.
- **X2D** uses local RTSPS. Enable **Settings → General → LAN Only Liveview** on the printer. Keep the Cloud connection mode. This local stream accepts a self-signed certificate.
- Install FFmpeg with `brew install ffmpeg` for X2D or Tapo video. UMS looks in /opt/homebrew/bin and /usr/local/bin.
- For an A1 mini, choose **Settings → Cameras → Add camera**. Select Tapo C100, C110 or C111, enter its private IPv4 address and the Camera Account credentials created under Advanced Settings in the Tapo app. Choose Standard or High quality. Tapo RTSP is unencrypted. Use a trusted network.
- Camera names default to **cam**. Duplicates receive a bracketed number. Choose **View** to test, or select a saved camera on Device. Leaving Device stops the viewer. UMS does not record footage.

**Settings** also includes printer management, per-printer Cloud sign-out, appearance, currency and library backups. **About** checks GitHub for stable Mac releases containing a DMG and opens Releases for manual installation.

### Print tracking

Under **Loaded filament**, select each spool before starting a job. UMS displays external feeds by default and adds trays when the printer reports an AMS. Linking a library spool records its identity locally and never operates the printer. Remove an existing link before assigning that spool elsewhere.

UMS tracks jobs it sees in progress. It ignores an old finished report at first connection. On successful completion, it checks matching Cloud task weights or the LAN printer's sliced 3MF over FTPS. LAN files must be accessible, within 128 MiB and contain per-material slice metadata. Cloud lookups retry for up to three minutes. If weights or routes are missing, or a link changed during printing, use **Recent prints → Review usage** to enter grams per spool. Only one settlement can succeed. UMS caps each deduction at the remaining balance. Failed and stopped prints are recorded without a deduction.

The 15-entry history is shared across printers. Older print entries expire, including unresolved entries. Spool weight history remains in the library. Library backups exclude printer profiles, links and jobs. After restoring inventory, re-link spools before printing.

## Requirements

The packaged app runs on macOS without a separate server. The local package was tested on Apple Silicon. To build from source use macOS with Xcode Command Line Tools, stable Rust with Cargo, Node.js 24 or newer and npm. The browser test also uses an installed copy of Google Chrome.

## Setup

```sh
git clone https://github.com/TotallyIndecisive/UMS.git
cd UMS
npm ci
```

## Run

```sh
npm run dev
```

This opens the desktop app and starts the local development server. The first Rust build can take several minutes. The development and packaged apps use the same library. Close one before editing in the other.

| Command | Purpose |
| --- | --- |
| `npm run test:video` | Local camera protocol tests with FFmpeg and OpenSSL |
| `npm run mock` | Browser preview on http://127.0.0.1:1420 with separate sample data |
| `npm run check` | Check Svelte, TypeScript and Rust |
| `npm test` | Run inventory and database tests |
| `npm run test:ui` | Test the interface in a fresh Chrome profile |
| `npm run test:lan` | Exercise local MQTT over TLS using a loopback simulator on port 8883 |
| `npm run test:native` | Build and run an offline debug WebView with a temporary SQLite library |
| `npm run build` | Build the standalone Mac application |
| `npm run package` | Build the application and disk image for the current architecture |

Find the results under `src-tauri/target/release/bundle/`. If the original app is installed, open the new build directly from this folder to avoid replacing a same-named application.

## Configuration and data

The library works offline without an account or printer. Settings controls the currency label and backups. Currency changes preserve the entered amounts without exchange-rate conversion. Prices are stored in hundredths, including when displayed as whole yen.

| Local data | Location |
| --- | --- |
| Library | `~/Library/Application Support/com.totallyindecisive.ums/ums.sqlite` |
| Backups | `~/Library/Application Support/com.totallyindecisive.ums/backups/` |
| Mock inventory | Browser storage on the mock origin |

**Back up** writes a JSON snapshot to the backups folder. **Export JSON** lets you choose a destination. In Finder, use Go to Folder to reach the backups directory. Treat these files as private inventory data.

**Import JSON** replaces the current library after confirmation. UMS validates the replacement and saves a backup of the previous library before writing. UMS snapshots restore preferences and weight history. A legacy Mac `db.json` imports spool IDs and supported inventory fields, including capacity in kilograms and remaining weight in grams. It starts a new opening balance for each spool. The source file is left intact. Keep it for older jobs, notes, custom profiles and configuration. Legacy costs use the selected currency.

## How it works

Svelte and TypeScript render the library. Tauri passes edits to Rust, which checks quantities, names and balances and saves the change and any weight adjustment together in SQLite. Each spool has an independent ID. The application rejects stale edits from another window. Reopen the app to refresh before retrying.

## Limitations and roadmap

Temperature presets are starting values. Check the material manufacturer's recommendations. Deleting a spool deletes its history. Archive an empty spool to retain it.

Monitoring ends when the app quits. Print data from the printer and Cloud may be incomplete. The development DMG has no Developer ID signature or Apple notarisation.

## Licence

[MIT](LICENSE). Space Grotesk is distributed under the [SIL Open Font License](src/assets/fonts/OFL.txt).

# Update My Spool

UMS tracks physical filament spools, remaining weight and inventory value on macOS. The Android preview includes the filament library, printer monitoring, loaded spool assignments, sliced models and cameras.

[Changelog](CHANGELOG.md) · [Manual checks](docs/testing.md)

UMS is open source under the [MIT licence](LICENSE). Fork it, adapt it or contribute fixes. If you’d like to support development, [donate on Ko-fi](https://ko-fi.com/totallyindecisive#payment-widget). All features are available without a donation.

## Features

- Browse spools grouped by material in a grid or list. Search by brand, material or name.
- Add, duplicate and edit spools. Pick a colour, plate and temperature ranges.
- Track remaining weight, record adjustments and archive empty spools.
- Check the proportional value of the remaining material. Spools at or below 20% count as critically low.
- Export and restore a local library, or import inventory from the earlier Mac app.

- Monitor A1 mini and X2D devices independently through LAN or Bambu Cloud.
- Link physical feeds to library spools, record print usage and review the latest 15 prints across all printers.

## Pair the Mac and Android libraries

1. Export a JSON backup on each device under **Settings → Preferences**. Finish any active prints before pairing.
2. Keep both apps open on the same trusted Wi-Fi. On the Mac choose **Settings → Sync → Pair Android device**. Allow local network access and incoming TCP traffic on port 49327. Keep the five-minute QR code private.
3. On Android open **Settings → Sync**. Scan the QR or enter the code. Choose **Use Mac library** for copies of the same spools. **Merge separate spools** adds distinct Android IDs. Rename conflicting spools first. The Mac supplies currency, loaded slots and recent print history. UMS backs up the Android inventory before replacing it.
4. Request pairing, compare the six characters on both screens and approve the matching request on the Mac. Check the last sync time on Android. Configure printer connections separately on each device.

One Mac and one Android installation can sync without an internet connection. Bambu Cloud still requires internet access. Android checks every eight seconds while running and can request **Sync now**. Pause keeps the Mac responsible for deductions. If the Mac changes IP address, enter its new private IPv4 address on Android. If both devices edit a record, resolve the conflict in Sync. A newer Mac weight history takes priority over a stale edit. Rename independently created spools with the same name and retry.

The Mac applies usage in one database transaction, retaining print identifiers beyond the 15 visible jobs. Android queues observations while offline. A print seen only on Android or without a reliable matching identity can need **Review usage**. Check for an existing receipt before manually recording such a print. Sync carries inventory, assignments, product mappings, currency and recent print details. Connection profiles, credentials, camera feeds, drafts and display preferences stay local. The encrypted sync message limit is 16 MiB.

Before unpairing, finish syncing and check pending reports on Android. Disconnect Android first, then disconnect the Mac. Both copies resume independent monitoring. Importing a replacement library requires disconnecting first.

## Scan and bulk add

Open **Filaments → Scan / bulk add**. Scan a package, type its barcode, enter a Bambu colour number or add a manual row. Lookup works offline using product identifiers from the [Open Filament Database](https://openfilamentdatabase.org), manual UMS mappings and Bambu Studio colour specifications. Confirm the variant, colour, capacity, remaining grams and temperature ranges on the label. Unknown codes can be remembered after editing. Remembered products are templates. Every physical spool gets a new ID.

For identical boxes, change quantity or use **Re-arm** while scanning. Choose per-row prices, a shared unit price or a total split across the order. UMS keeps the draft locally until you save. Review up to 500 spools per batch. The regular Add spool editor also supports multiple copies.

## Connect a printer

Open **Device → Add device**. Choose a name, model and connection. Each printer runs its own status subscription while UMS is open, including when you switch tabs. Use **Connection settings** on the selected printer to replace credentials, change connection type or remove it.

- **LAN** uses the printer's local IPv4 address, serial number and access code. Enable the printer's local access and developer settings if required. Only use trusted local networks. LAN MQTT and FTPS accept self-signed printer certificates.
- **Cloud** uses a Bambu access token and account region. Choose **Find account printers** and select the device. Re-enter an expired token in Connection settings. The unofficial Bambu interface can change and Bambu's terms may restrict use. Cloud connections verify server certificates. Cloud monitoring is read-only. External spool and X2D AMS 2 Pro settings travel over a separate direct LAN connection when available.

UMS stores printer tokens, camera credentials and LAN access codes in an owner-only file called `printer-profiles.json` under its application data folder. The file is unencrypted. Removing a device deletes its saved profile. Never share that file.

### Device preview and video

The **3D model** tab reads the current sliced file over local FTPS and follows the reported layer. Drag to orbit, scroll to zoom or move the layer slider to inspect the toolpaths. Reset resumes following the printer. **Open file** accepts sliced .3mf and .gcode files up to 128 MiB for viewing only. Printer samples and some Cloud jobs do not expose the file. The viewer uses the print plate when reported and otherwise defaults to the first plate.

- Both built-in cameras require the same local network as the printer. Cloud status can work away from home. If automatic address discovery fails, enter the local IP in Connection settings.
- **A1 mini** uses the printer’s TLS camera service. Close other live viewers first.
- **X2D** uses local RTSPS. Enable **Settings → General → LAN Only Liveview** on the printer. Keep the Cloud connection mode. This local stream accepts a self-signed certificate.
- On macOS install FFmpeg with `brew install ffmpeg` for X2D or Tapo video. UMS looks in /opt/homebrew/bin and /usr/local/bin.
- On Android select either printer. On macOS use the A1 mini. Choose **Settings → Cameras → Add camera**. Select Tapo C100, C110 or C111, enter its private IPv4 address and the Camera Account credentials created under Advanced Settings in the Tapo app. Choose Standard or High quality. Tapo RTSP is unencrypted. Use a trusted network.
- Camera names default to **cam**. Duplicates receive a bracketed number. Choose **View** to test, or select a saved camera on Device. Leaving Device stops the viewer. UMS does not record footage.

**Settings** also includes printer management, per-printer Cloud sign-out, appearance, currency and library backups. **About** checks GitHub for stable Mac releases containing a DMG and opens Releases for manual installation.

### Load or unload over LAN

On macOS and Android, open **Device → Loaded filament** for an A1 mini or X2D configured in LAN mode. Cloud profiles hide physical controls. A LAN profile requires a reachable printer that permits local commands. Stay beside the printer throughout the change. The nozzle can heat and the feed mechanism can move. Follow the printer display.

- **Unload** appears in red for a detected, occupied feed. Confirm with **Start unload**. Tick **Choose the next spool** before or during unloading to prepare a replacement from your library. The choice stays local to this feed until loaded or UMS quits. By default, confirm **Start load** separately.
- For a timed swap, set **Auto-load after removal** to **5**, **10** or **15 seconds**. The countdown starts once UMS confirms the unload and the printer is ready. Keep the dialog visible. Cancel the timer, close the dialog or hide UMS to disarm a queued load. Once sent, a physical command continues. Insert the new filament when prompted. UMS applies its library settings after the load is confirmed.
- **Load** appears in green for an available feed with an empty nozzle. On a standalone A1 mini, the empty sensor allows loading during cooldown even with a previous library link. A confirmed load replaces that link. Select a library spool, check the requested temperature and confirm with **Start load**. For the X2D, check the displayed destination and select a nozzle if both are empty. An AMS 2 Pro tray needs a detected spool first. Unloading retracts material from the nozzle. Follow the printer prompts for removing or replacing the physical spool.
- Both buttons stay disabled while printing, preparing, paused, offline or waiting for reliable sensor data. A saved library assignment can differ from the physical sensor. Verify the actual feed before using **Unlink spool** to correct a stale assignment.
- On a standalone A1 mini, UMS checks for a stable sensor change over at least two seconds. A later cooling report can confirm stability even if it omits the unchanged sensor field. Load requests use the midpoint of the saved nozzle range, restricted to ranges within 150–300 °C. Unload requests use the [Bambu Studio default](https://github.com/bambulab/BambuStudio/blob/master/src/slic3r/GUI/DeviceManager.hpp) of 210 °C. Use the printer directly if the displayed temperature is inappropriate for the material.
- Closing the progress dialog leaves the command running. If the connection drops or confirmation times out, check the printer before doing anything else. UMS never automatically retries motion or sends fallback extrusion instructions. Loading and unloading leave spool weights unchanged.

The [Bambu Studio filament command](https://github.com/bambulab/BambuStudio/blob/master/src/slic3r/GUI/DeviceManager.cpp) is implemented against simulated printers. Physical firmware compatibility still needs testing.

### Print tracking

Under **Loaded filament**, select each spool before starting a job. UMS displays external feeds by default and adds trays when the printer reports an AMS. Remove an existing link before assigning that spool elsewhere.

1. If you changed filament using the printer screen, finish loading first. While idle, open **Device → Loaded filament**. Select the external position or the X2D’s specific **AMS 2 Pro** slot (A1–A4 on the first unit) and choose the matching library spool.
2. UMS saves the link and sends the material preset, colour and nozzle temperature range over local MQTT. This changes spool metadata only. It does not drive the extruder or start heating. The printer must report the selected AMS 2 Pro slot as loaded and ready. UMS leaves RFID-managed spools, other AMS types and unlinking local to the library.
3. Wait for confirmation. If UMS reports that it only saved the link, check the printer display before using **Retry**. A Cloud-connected printer must also allow local MQTT on the same network. Some firmware requires LAN Only and Developer Mode, which can disable Cloud services. UMS never changes those modes. A failed attempt is never replayed on reconnect.

UMS tracks jobs it sees in progress. It ignores an old finished report at first connection. On successful completion, it checks matching Cloud task weights or the LAN printer's sliced 3MF over FTPS. LAN files must be accessible, within 128 MiB and contain per-material slice metadata. Cloud lookups retry for up to three minutes. If weights or routes are missing, or a link changed during printing, use **Recent prints → Review usage** to enter grams per spool. Only one settlement can succeed. UMS caps each deduction at the remaining balance. Failed and stopped prints are recorded without a deduction.

The 15-entry history is shared across printers. Older print entries expire, including unresolved entries. Spool weight history remains in the library. Library backups exclude printer profiles, links and jobs. After restoring inventory, re-link spools before printing.

## Requirements

The packaged app runs on macOS without a separate server. The local package was tested on Apple Silicon. To build from source use macOS with Xcode Command Line Tools, stable Rust with Cargo, Node.js 24 or newer and npm. The browser test also uses an installed copy of Google Chrome.

## Install on an Apple Silicon Mac

Once a stable release is published, use the DMG from [GitHub Releases](https://github.com/TotallyIndecisive/UMS/releases/latest) or the matching Terminal installer. No Node or Rust installation is needed to run the packaged app.

```sh
curl -fsSL https://github.com/TotallyIndecisive/UMS/releases/latest/download/install.sh | bash
```

This runs a script from the release. You can download and review it first. It verifies the version-specific ZIP and app signature and installs in `~/Applications` without sudo. Quit UMS and use `bash -s -- --replace` in place of `bash` for an intentional replacement. Back up your library before changing versions. Ad hoc builds do not establish publisher identity and macOS may block them. See [release and testing instructions](docs/releases.md).

## Setup from source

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
| `npm run test:lan` | Check status, load and unload commands, external spools and AMS settings against a loopback TLS simulator on port 8883 |
| `npm run test:native` | Build and run an offline debug WebView with a temporary SQLite library |
| `npm run build` | Build the standalone Mac application |
| `npm run package` | Build the Apple Silicon app and disk image |
| `npm run version:check` | Validate the shared version and lockfiles |
| `npm run test:release` | Stage local release assets and test the installer with a disposable home directory |

Find the results under `src-tauri/target/release/bundle/`. If the original app is installed, open the new build directly from this folder to avoid replacing a same-named application.

## Configuration and data

The library and printer profiles are stored on your device. Pairing shares library data with your chosen device. Optional Bambu Cloud connections and manual GitHub update checks use their respective online services.

The yellow cup beside the theme switch uses a bundled icon. UMS contacts no Ko-fi services at startup. Selecting the cup opens the public donation page in your browser without attaching inventory, printer or account details. Ko-fi handles payments outside UMS.

Keep personal exports, screenshots and diagnostics outside the repository. Before publishing a fork or submitting a change, review the staged diff for private data, including files saved under custom names.

The library works offline without an account or printer. Settings controls the currency label and backups. Currency changes preserve the entered amounts without exchange-rate conversion. Prices are stored in hundredths, including when displayed as whole yen.

| Local data | Location |
| --- | --- |
| Library | `~/Library/Application Support/com.totallyindecisive.ums/ums.sqlite` |
| Backups | `~/Library/Application Support/com.totallyindecisive.ums/backups/` |
| Mock inventory | Browser storage on the mock origin |

**Back up** writes a JSON snapshot to the backups folder. **Export JSON** lets you choose a destination. In Finder, use Go to Folder to reach the backups directory. Treat these files as private inventory data.

**Import JSON** replaces the current library after confirmation. UMS validates the replacement and saves a backup of the previous library before writing. UMS snapshots restore preferences and weight history. A legacy Mac `db.json` imports spool IDs and supported inventory fields, including capacity in kilograms and remaining weight in grams. It starts a new opening balance for each spool. The source file is left intact. Keep it for older jobs, notes, custom profiles and configuration. Legacy costs use the selected currency.

## How it works

Svelte and TypeScript render the library. The desktop entry point starts the shared Rust library in `src-tauri/src/lib.rs`. Rust handles HTTPS and ZIP reading. Mac FTPS, FFmpeg and system URL opening are isolated in `src-tauri/src/platform/macos.rs`. Tauri passes edits to Rust, which checks quantities, names and balances and saves the change and any weight adjustment together in SQLite. Each spool has an independent ID. The application rejects stale edits from another window. Reopen the app to refresh before retrying.

## Limitations and roadmap

Temperature presets are starting values. Check the material manufacturer's recommendations. Deleting a spool deletes its history. Archive an empty spool to retain it.

The Mac checks for updates only when you click Check for updates in Settings → About. Monitoring ends when the app quits. Print data from the printer and Cloud may be incomplete. The development DMG has no Developer ID signature or Apple notarisation.

## Licence

[MIT](LICENSE). Space Grotesk is distributed under the [SIL Open Font License](src/assets/fonts/OFL.txt).

## Android preview

Use Android Studio with SDK 36, platform tools, NDK 28.2.13676358 and JDK 21. On macOS the npm commands detect the standard Android Studio and SDK locations. For other locations set `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME`. Use a current Android System WebView.

```sh
npm ci
rustup target add aarch64-linux-android armv7-linux-androideabi
npm run test:android
npm run build:android
adb devices
adb -s SERIAL install -r dist-android/UMS-v0.1.0-android-arm-debug.apk
```

Replace SERIAL with the tablet ID after enabling USB debugging and approving your Mac. The APK includes both ARM architectures and runs offline. Use `npm run build:android -- --tablet` for a faster ARM64-only build if the target supports it. Use `npm run android` for development with a connected device or emulator. The layout suite uses local Chrome with sample data.

Each installation has a separate inventory. Use Settings → Preferences → Export JSON before uninstalling or changing signing keys. Import JSON previews a replacement, with a local backup before confirmation takes effect. Use Settings → Sync to pair the libraries. Unpaired installations deduct usage independently. Debug APKs stay local and are excluded from public releases.

### Connecting a printer on Android

1. Open Device → Add device and choose LAN or Cloud for that printer. LAN uses the private IPv4 address, serial number and eight-character access code. Cloud uses a Bambu access token and the account region. Use Find account printers to select one.
2. Use Settings → Connected devices to edit or remove a printer. Settings → Bambu Cloud supports renewal and sign-out. Android Keystore protects the saved profiles. Library exports exclude them.
3. After loading filament, select the physical position under Device → Loaded filament. Choose a library spool. External feeds and X2D AMS 2 Pro positions support local updates. Wait for confirmation before assuming the printer applied the change. Use Retry after resolving connection or loading issues. RFID-managed slots stay under printer control.
4. Cloud monitoring can work away from home. Printer writes require trusted local Wi-Fi, a reachable printer IP and permission for local commands. Set the local IP manually if detection fails. LAN uses self-signed printer certificates.
5. Keep UMS open while monitoring. Android may suspend background work. Check Recent prints for usage needing review when Cloud task data or local sliced files are missing. Android uses native Media3 playback for X2D and Tapo video. No FFmpeg installation is needed on Android.

### Android viewer

In Device, select **3D model**, **Built-in** or a saved external camera. Use the expand button for landscape fullscreen. Tap it again or press Back to restore your previous orientation. Drag the model to orbit, pinch to zoom and use the slider to inspect individual layers. Large prints use a reduced segment budget on mobile.

Add a Tapo C110 from **Settings → Cameras** under the printer you want to monitor. Use the camera’s local Camera Account. Standard selects stream 2 and High selects stream 1. Use an H.264 stream on trusted Wi-Fi. The X2D built-in viewer checks the local TLS certificate against the saved printer serial. Camera access and automatic model downloads require a local connection even with Cloud monitoring.

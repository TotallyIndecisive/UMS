# Offline acceptance checks

Use `npm run mock` for sample inventory, or run `npm run test:native` to exercise the actual desktop storage with disposable data. The normal desktop app shares its library with the packaged build.

1. In a fresh library, add Blue PLA Basic at 1,000 g capacity, 500 g remaining and £20. Check for 0.50 kg and £10.00 remaining.
2. Duplicate Blue. Confirm Blue (2) appears with its own history. Edit the copy to 200 g. Only the copy should appear under Critically low.
3. Change the copy’s brand, colour, material and temperature range. Search for its new details. A remaining weight above capacity or a reversed temperature range must prevent saving.
4. Set the copy to zero and archive it. Check that the active totals return to the first spool alone. Restore the copy from Archived.
5. Change currency, theme and layout. Quit and reopen to check persistence. Confirm both spools retain their history.
6. Export JSON. Delete the copy and then import the snapshot. Confirm the copy returns. Check that a pre-import backup exists. Only use a test library for replacement checks.
7. Launch the packaged application with the development server stopped. Verify the library opens and the font, colour picker and reel previews work.

## Printer checks

1. Open Device and verify the selected printer's live temperatures and last report. Add an A1 mini over LAN using its IP, serial and access code. With no AMS attached, expect a single external feed.
2. Switch to the X2D. Confirm both nozzles, the bed and any detected AMS trays. Link the correct spools before printing.
3. Record each starting balance. Monitor one short print through completion with UMS open. Compare the history receipt with the sliced weights. If automatic data is unavailable, enter grams once under Review usage.
4. Reopen UMS and check the balance and history have not changed again. Confirm switching printers keeps the same recent prints.

### Preview and camera checks

Run `npm run test:video` for loopback TLS, RTSP and RTSPS readers. Use `npm run test:native` to exercise a disposable signed-out profile, duplicate camera names, removal, reload and offline G-code rendering.

1. Start Device with a real sliced job. Compare the plate and layer count to Bambu Studio. Orbit, zoom, inspect a lower layer and reset. Try Open file with a different sliced file while offline.
2. Check built-in feeds separately. On the X2D toggle local live view in printer settings and retry. No change to Cloud mode is necessary.
3. Add two cameras named cam to the A1 mini in Settings. Verify cam and cam[2], edit a name with a blank password, restart and check the feed again. Remove one camera. The X2D should never offer either external feed.
4. Switch printers and leave Device while watching video. Check that the old stream closes. Verify passwords are absent from exported library JSON.

### External spool and AMS 2 Pro synchronisation

Run `npm run test:lan` to check all three external positions, AMS A1–A4 and B3 on a second AMS against a simulated TLS MQTT printer. `npm test` covers the busy, empty sensor, refused, unconfirmed, offline and retry paths. Browser mock confirmations are simulated.

For a manual hardware test, finish loading on the printer, choose its external spool in UMS and compare the colour and material on the printer display. Verify that the other X2D external feed and AMS entries stay unchanged. A Cloud profile can show live temperatures even when local MQTT commands are unavailable. In that case, expect a saved library link and a Retry button. Do not enable a different connection mode mid-print.

For the X2D, insert an untagged spool into the AMS 2 Pro and wait for detection. While the printer is idle, choose that slot in Loaded filament and select the matching library spool. Compare the material and colour on the printer display. Check the neighbouring trays and external positions are unchanged. Unlinking only removes the UMS assignment. Ensure RFID-managed spools remain under AMS control.

## Android preview

- Run `npm run test:android` for touch and overflow checks across nine viewports. Set `UMS_SCREENSHOTS` to a temporary directory to review the layouts.
- Install the debug APK from the README. Test an empty library offline. Add a spool, rotate while editing, save, force-stop and reopen. Verify the weight, price, temperature ranges, dark mode and currency.
- On a phone and the Tab A7 Lite check the keyboard, Back button and gesture navigation, split screen, larger display size and font scale. Verify the last card and all editor actions scroll clear of the navigation controls.
- Export a disposable inventory through Android Files. Cancel an import, then import the export, confirm the count and check history after restarting. Test malformed input and verify the library remains intact.
- Test an upgrade from the same Mac with the same signing key using `adb install -r`. Export a separate copy before changing signing keys or clearing app storage.

### Android printer checks

- Use `npm run test:android` for touch layouts and mock Cloud, external spool and AMS flows. Run `npm run test:lan` for the shared Rust transport with a local TLS broker.
- On Samsung hardware add an A1 mini over LAN and an X2D through Cloud. Verify reconnect after restart, switching, temperatures, job progress, token renewal and sign-out.
- With a physically loaded spool and idle printer, compare confirmed material, colour and temperature against the printer panel. Verify empty or RFID-managed slots and printing states prevent writes. Disconnect Wi-Fi and check the local assignment remains available for retry.
- Check local FTPS session reuse and Cloud weights after a completed print, then restart. Verify one deduction per job and manual review when metadata is missing. Check the 15-print limit across devices.

### Android model and camera checks

- Run `npm run test:android` for simulated models, fullscreen navigation and camera setup. Run `npm run test:video` for the shared A1 mini reader and desktop RTSP fixtures.
- On Android use an active LAN print and a Cloud print on the same local network. Confirm FTPS download, plate selection, layer following, touch orbit, pinch and manual G-code and sliced 3MF loading.
- Check A1 mini built-in video, X2D LAN Only Liveview over TLS and both C110 quality settings. Test a wrong password and network interruption. Confirm leaving Device stops playback.
- Switch sources in fullscreen. Exit using both Back and the expand button. Check previous orientation and layer selection. Restart UMS and edit each printer connection to confirm cameras remain attached.

### Shared library on Mac and Galaxy Tab A7 Lite

Use disposable spools and export both libraries first. Pair between prints. Keep UMS open on both devices.

1. Choose **Settings → Sync** on the Mac, start pairing and scan the code from Android. Compare the short codes before approving. Use the Mac library for an existing copy. Verify the last sync time on Android and check both balances.
2. On Android, scan a box under **Filaments → Scan / bulk add**. Hold one code still for several seconds. Confirm it adds only one row and one spool. Try re-arming, undo, a manual code and an unknown product. Close and reopen the draft. Split £20 across three copies and check £6.67, £6.67 and £6.66. Save and verify three unique names on the Mac. Rescan to check the remembered product.
3. Set a library spool under **Device → Loaded filament** on one device. Verify the assignment appears on the other with no second write to the printer. Confirm both profiles use the same printer serial.
4. Record starting weights. Monitor a print on both devices. Check for one recent job and one adjustment per used spool on each device. Try a second run of the same file. Check that the second job has its own deduction. Repeat with the A1 mini and with two X2D feeds.
5. Pause sync during a print with both monitors open. Resume after completion. Repeatedly use **Sync now**, then restart both apps and verify balances. If only the tablet saw the print, check **Review usage** against existing receipts before entering weights.
6. Edit the same spool offline on both devices. Verify that conflicting edits require a choice and that keeping a stale tablet edit cannot overwrite a newer Mac deduction. Confirm recovery after the Mac sleeps or changes address.
7. Once there are no pending changes, disconnect the tablet, then the Mac. Verify the old invite no longer pairs. Avoid monitoring the same print independently after disconnecting.

### Physical filament changes

1. Run `npm run test:lan` for a simulated A1 mini unload, five-second timed replacement, colour update and X2D AMS load. The A1 mini reports removal once, keeps the previous tray number and then sends cooling data. The fixture checks the target, nozzle, temperature, single command and delayed sensor confirmation. Run `npm run test:ui` and `npm run test:android` for both Device interfaces.
2. Leave the X2D on Cloud for the first pass. Verify it shows no physical controls. With the A1 mini on LAN, verify that both controls are disabled during a print and a pause. Check them again after the printer returns to idle.
3. Stay beside the idle A1 mini with a known external spool. Check the nozzle temperature and feed displayed before confirming. Follow all printer prompts. Verify red Unload, the progress dialog, optional replacement selection and a cleared assignment after the sensor settles.
4. With the timer off, check that preselection alone causes no motion. Reopen Load, verify the chosen spool and confirm separately. Verify the printer settings, paired library, unchanged weight and disabled Load button.
   - Check that an initially empty A1 mini allows Load during idle cooldown with a stale library link.
   - Repeat with a replacement selected and a 10-second delay. Confirm the countdown begins after removal confirmation, then check one load and the new colour. Repeat with 15 seconds and cancel during the countdown. Check that no load starts.
5. When an X2D is available on LAN, compare both reported nozzle routes to the printer before confirming. Check each supported external feed and an AMS 2 Pro slot. Ensure the other head and neighbouring tray assignments stay unchanged. Skip any uncertain routing.
6. For a rejected or interrupted operation, check the physical printer first. Confirm UMS never resends the motion on reconnect and that a manual inventory correction remains available.

# UMS release guide

One repository and one stable tag cover the supported platforms. The initial package targets Apple Silicon macOS 12 and later. Android has a local debug build only. There is no automatic updater or background release polling.

## Local test on the MacBook

Run these commands from UMS after `npm ci`.

```sh
npm run check
npm test
npm run test:ui
npm run test:lan
npm run test:video
npm run test:native
npm run test:release
```

The browser, native smoke and protocol tests use fixtures. The video fixture requires FFmpeg. The installer test changes HOME to a temporary directory and checks replacement, a damaged archive, an unrelated application and preservation of a sample library. No release is published. Use `npm run dev` for the normal application or `npm run mock` for sample data. The normal Mac app uses the real library.

The final files are under `release/vX.Y.Z/`. The ZIP contains the standalone app. The installer embeds the version and ZIP SHA-256, checks bundle identity, version and signature, then moves the verified app into place. Existing installations are refused unless the owner explicitly requests replacement. The release script and archive share a GitHub trust boundary. A checksum detects corruption. Ad hoc signing provides integrity without a verified publisher.

To install the staged v0.1.0 build locally, quit UMS first and run the following only if you want a copy in your actual Applications folder.

```sh
bash release/v0.1.0/install.sh --local release/v0.1.0
```

## Version and notes

- `package.json` supplies the UI version. Run `npm run version:set -- X.Y.Z` with a real stable version when changing it. This edits manifests and lockfiles only. It does not commit, tag or publish.
- Use `npm run version:check -- v0.1.0` to verify an exact tag. The Android version code is major × 1,000,000 + minor × 1,000 + patch. Each minor and patch is limited to 999.
- Update CHANGELOG.md and create `docs/releases/vX.Y.Z.md` with Shared, macOS and Android headings. Explicitly state when a platform has no significant changes or no package.

## GitHub Actions

- Ordinary main-branch pushes and pull requests run checks only. After the workflows reach the default branch, manually running **UMS release** creates a test artifact without publishing or using Apple signing credentials.
- Pushing a stable matching tag starts the publication workflow. The owner manages commits, branch pushes and tags. Build jobs have read-only repository permissions.
- The release job checks the release notes file for the tag, packages the app, tests the installer, then transfers assets to a separate publishing job. That job needs repository contents write permission. It creates a draft, downloads and compares every file, and publishes after verification. No personal access token is required.
- If a job fails after draft creation, inspect the existing draft before retrying. A rerun will not overwrite it. Do not move published tags.
- When Android is ready, add its verified signed APK to this same workflow and make publication depend on both builds. No Android assets are advertised now.

## Optional Apple signing

With no signing credentials, packaging uses an ad hoc signature for testing. With Apple signing configured, the build requires the complete set below and verifies Gatekeeper acceptance and the stapled notarisation ticket. Keep credentials out of project files. See [Tauri’s macOS signing guide](https://v2.tauri.app/distribute/sign/macos/).

| GitHub Actions secret or local environment variable | Value |
| --- | --- |
| APPLE_CERTIFICATE | Base64-encoded Developer ID Application .p12 |
| APPLE_CERTIFICATE_PASSWORD | Password for the exported certificate |
| APPLE_SIGNING_IDENTITY | Full Developer ID Application signing identity |
| APPLE_ID | Apple account for notarisation |
| APPLE_PASSWORD | App-specific password |
| APPLE_TEAM_ID | Apple developer team identifier |

Only trusted maintainers should be able to create release tags. Restrict tag creation with GitHub repository rules. Do not commit signing keys or their backups.

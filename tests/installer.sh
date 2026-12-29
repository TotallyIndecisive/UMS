#!/bin/bash
set -euo pipefail
version=$(node -p "require('./package.json').version")
artifacts="$PWD/release/v$version"
sandbox=$(mktemp -d "${TMPDIR:-/tmp}/ums-test.XXXXXXXX")
trap 'rm -rf "$sandbox"' EXIT
export HOME="$sandbox/test home"
app="$HOME/Applications/Update My Spool.app"
script="$artifacts/install.sh"
(cd "$artifacts" && shasum -a 256 -c SHA256SUMS)
bash -n "$script"
mkdir -p "$app" "$sandbox/bad" "$HOME/Library/Application Support/com.totallyindecisive.ums"
library="$HOME/Library/Application Support/com.totallyindecisive.ums/ums.sqlite"
echo unchanged > "$library"
echo original > "$app/legacy"
if bash "$script" --local "$artifacts" --replace 2>"$sandbox/error"; then exit 1; fi
grep -q 'different application' "$sandbox/error"
test -f "$app/legacy"
mv "$app" "$sandbox/legacy"
bash -s -- --local "$artifacts" < "$script"
codesign --verify --deep --strict "$app"
test -x "$app/Contents/MacOS/ums"
if bash "$script" --local "$artifacts" 2>"$sandbox/error"; then exit 1; fi
grep -q 'Already installed' "$sandbox/error"
echo corrupt > "$sandbox/bad/UMS-v$version-macos-arm64.zip"
if bash "$script" --local "$sandbox/bad" --replace 2>"$sandbox/error"; then exit 1; fi
grep -q 'checksum mismatch' "$sandbox/error"
codesign --verify --deep --strict "$app"
bash "$script" --local "$artifacts" --replace
test "$(cat "$library")" = unchanged
test -z "$(find "$HOME/Applications" -name '.ums-install.*' -print)"
echo 'Isolated Mac install, replacement, data preservation and failure checks passed.'

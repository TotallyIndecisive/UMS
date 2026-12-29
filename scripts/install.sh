#!/bin/bash
# Release template. Package the matching app and installer together with npm run release:macos.
# Keep everything inside one function so an interrupted pipe cannot run a partial installer.
install_ums() (
  set -euo pipefail
  PATH=/usr/bin:/bin:/usr/sbin:/sbin
  umask 077
  version='@VERSION@'
  digest='@SHA256@'
  signing='@SIGNING@'
  filename="UMS-v$version-macos-arm64.zip"
  app='Update My Spool.app'
  bundle_id='com.totallyindecisive.ums'
  target="$HOME/Applications"
  local_dir=''
  replace=no
  fail() { printf 'UMS installation stopped. %s\n' "$1" >&2; exit 1; }
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --replace) replace=yes ;;
      --local) shift; local_dir="${1:?Supply the local release directory}" ;;
      --help) echo 'Options: --replace (replace this UMS app only) or --local DIRECTORY (offline test)'; exit 0 ;;
      *) fail "Unknown option $1" ;;
    esac
    shift
  done
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail 'Use install.sh from a packaged GitHub release.'
  [ "$(uname -s)" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] || fail 'This build requires an Apple Silicon Mac.'
  [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 12 ] || fail 'macOS 12 or newer is required.'
  [ "$(id -u)" != 0 ] || fail 'Run as your normal user without sudo.'
  mkdir -p "$target"
  dest="$target/$app"
  info() { /usr/libexec/PlistBuddy -c "Print :$2" "$1/Contents/Info.plist"; }
  [ ! -L "$dest" ] || fail 'The destination is a symbolic link.'
  if [ -e "$dest" ]; then
    [ "$(info "$dest" CFBundleIdentifier)" = "$bundle_id" ] || fail 'A different application already uses this name.'
    [ "$replace" = yes ] || fail 'Already installed. Quit UMS and run with --replace to replace the app.'
    if pgrep -x ums >/dev/null; then fail 'Quit UMS before replacing it.'; fi
  fi
  tmp=$(mktemp -d "$target/.ums-install.XXXXXX")
  cleanup() {
    if [ -d "$tmp/previous" ] && [ ! -e "$dest" ]; then
      mv "$tmp/previous" "$dest" || { echo "Recover the old app from $tmp/previous" >&2; return; }
    fi
    rm -rf "$tmp"
  }
  trap cleanup EXIT
  trap 'exit 1' HUP INT TERM
  if [ -n "$local_dir" ]; then
    cp "$local_dir/$filename" "$tmp/app.zip"
  else
    curl -q --proto '=https' --proto-redir '=https' --fail --location --show-error --silent \
      --retry 2 --connect-timeout 15 --max-time 300 \
      "https://github.com/TotallyIndecisive/UMS/releases/download/v$version/$filename" -o "$tmp/app.zip"
  fi
  actual=$(shasum -a 256 < "$tmp/app.zip" | awk '{print $1}')
  [ "$actual" = "$digest" ] || fail 'Archive checksum mismatch.'
  ditto -x -k "$tmp/app.zip" "$tmp/unpacked"
  staged="$tmp/unpacked/$app"
  [ ! -L "$staged" ] && [ -x "$staged/Contents/MacOS/ums" ] || fail 'Invalid application bundle.'
  [ "$(info "$staged" CFBundleIdentifier)" = "$bundle_id" ] || fail 'Unexpected application identifier.'
  [ "$(info "$staged" CFBundleShortVersionString)" = "$version" ] || fail 'Unexpected application version.'
  codesign --verify --strict --deep "$staged"
  if [ "$signing" = developer-id ]; then
    spctl --assess --type execute "$staged"
  else
    echo 'This build is ad hoc signed and has no Apple notarisation. macOS may block it.'
  fi
  if [ -e "$dest" ]; then mv "$dest" "$tmp/previous"; fi
  mv "$staged" "$dest"
  printf 'Installed UMS v%s in %s\n' "$version" "$dest"
)
install_ums "$@"

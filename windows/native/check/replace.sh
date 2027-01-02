#!/usr/bin/env bash
set -euo pipefail

previous="$(cd "${1:?the folder with the source of the previous app}" && pwd)"
cd "$(dirname "$0")/../../.."

native="$PWD/windows/native"
served="$native/target/check/served"
work="$(mktemp -d)"
base=http://127.0.0.1:8765
feed="$base/latest.json"
mkdir -p "$served"

export PACKING=quick TAURI_SIGNING_PRIVATE_KEY_PASSWORD=throwaway
npx --yes @tauri-apps/cli@2.13.1 signer generate --ci -p "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" -w "$work/key" > /dev/null
TAURI_SIGNING_PRIVATE_KEY="$(cat "$work/key")"
export TAURI_SIGNING_PRIVATE_KEY
public_key="$(cat "$work/key.pub")"

for version in 0.3.0 0.1.0; do
  (cd "$previous" && scripts/desktop-test-build.sh "$version" nsis "$public_key" "$feed" "$work/$version")
done

(
  cd "$native"
  export TETHER_EDITION=replacing TETHER_VERSION=0.2 TETHER_UPDATE_KEY="$public_key" TETHER_UPDATE_FEED="$feed"
  export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
  cargo build --locked --release -p tether-native
  [[ -f target/debug/tether-native-stage.exe ]] || cargo build --locked -p tether-native-stage
  installer/build.sh 0.2
  installer/sign.sh 0.2 target/installer/Tether_0.2.0_x64-setup.exe
)

offer() {
  local installer="$2"
  cp "$installer" "$served/$1.exe"
  "$native/installer/manifest.sh" "$1" "$base/$1.exe" "$installer.sig" > "$served/$1.json"
}
offer 0.2 "$native/target/installer/Tether_0.2.0_x64-setup.exe"
offer 0.3 "$work/0.3.0/Tether_0.3.0_x64-setup.exe"
cp "$work/0.1.0/Tether_0.1.0_x64-setup.exe" "$work/first.exe"

mkdir "$work/playwright"
(cd "$work/playwright" && npm install --silent --no-save playwright-core@1.57.0)
cp "$native/check/previous-app.mjs" "$work/playwright/"

pwsh -File "$native/check/replace.ps1" -Out "$native/target/check/replace" -Served "$served" \
  -First "$(cygpath -w "$work/first.exe")" -Driver "$(cygpath -w "$work/playwright/previous-app.mjs")"
rm -rf "$served"

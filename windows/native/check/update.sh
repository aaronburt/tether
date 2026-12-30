#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

served=target/check/served
keys="$(mktemp -d)"
mkdir -p "$served"

export COMPRESSOR=zlib TAURI_SIGNING_PRIVATE_KEY_PASSWORD=throwaway
npx --yes @tauri-apps/cli@2.13.1 signer generate --ci -p "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" -w "$keys/key" > /dev/null
TAURI_SIGNING_PRIVATE_KEY="$(cat "$keys/key")"
TETHER_UPDATE_KEY="$(cat "$keys/key.pub")"
export TAURI_SIGNING_PRIVATE_KEY TETHER_UPDATE_KEY
export TETHER_UPDATE_FEED=http://127.0.0.1:8765/latest.json
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_INCREMENTAL=1

for version in 0.2 0.1; do
  TETHER_VERSION=$version cargo build --locked --release -p tether-native
  installer/build.sh "$version"
done

installer=target/installer/tether-native-0.2-setup.exe
installer/sign.sh 0.2 "$installer"
installer/manifest.sh 0.2 http://127.0.0.1:8765/genuine.exe "$installer.sig" > "$served/genuine.json"
cp "$installer" "$served/genuine.exe"
pwsh -File check/update.ps1 -Out target/check/update -Served "$served"
rm -rf "$served"

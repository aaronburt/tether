#!/usr/bin/env bash
set -euo pipefail

installer="$1"
root="$(pwd)"
work="$(mktemp -d)"
port=8765
base="http://127.0.0.1:$port"
cli=@tauri-apps/cli@2.13.1

export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=throwaway
npx --yes "$cli" signer generate --ci -p "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" -w "$work/key" > /dev/null
export TAURI_SIGNING_PRIVATE_KEY="$(cat "$work/key")"
pubkey="$(cat "$work/key.pub")"

debugging="--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=9222"
window="$(jq -c --arg args "$debugging" '.app.windows[0] + {additionalBrowserArgs: $args}' desktop/app/tauri.conf.json)"

quick=()
for package in tether-core tether-link tether-desktop; do
  quick+=(--config "profile.release.package.$package.opt-level=0" --config "profile.release.package.$package.codegen-units=256")
done
export CARGO_INCREMENTAL=1

build() {
  jq -n --arg version "$1" --arg pubkey "$pubkey" --arg endpoint "$base/latest.json" --argjson window "$window" \
    '{version: $version,
      app: {windows: [$window]},
      plugins: {updater: {pubkey: $pubkey, endpoints: [$endpoint], dangerousInsecureTransportProtocol: true}},
      bundle: {createUpdaterArtifacts: true}}' > "$work/config.json"
  rm -rf target/release/bundle
  (cd desktop/app && npx --yes "$cli" build --bundles "$installer" --config "$(cygpath -w "$work/config.json")" -- --locked "${quick[@]}")
  mkdir -p "$work/$2/$installer"
  cp target/release/bundle/"$installer"/* "$work/$2/$installer/"
}

build 0.2.0 new
build 0.1.0 old

mkdir "$work/playwright"
(cd "$work/playwright" && npm install --silent --no-save playwright-core@1.57.0)
cp "$root/scripts/update-test.mjs" "$work/playwright/"
node "$work/playwright/update-test.mjs" "$installer" "$(cygpath -w "$work")" "$port"

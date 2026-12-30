#!/usr/bin/env bash
set -euo pipefail

version="$1"
installer="$2"
public_key="$3"
feed="$4"
out="$5"

debugging="--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=9222"
window="$(jq -c --arg args "$debugging" '.app.windows[0] + {additionalBrowserArgs: $args}' desktop/app/tauri.conf.json)"

quick=()
for package in tether-core tether-link tether-desktop; do
  quick+=(--config "profile.release.package.$package.opt-level=0" --config "profile.release.package.$package.codegen-units=256")
done
export CARGO_INCREMENTAL=1

mkdir -p "$out"
jq -n --arg version "$version" --arg pubkey "$public_key" --arg endpoint "$feed" --argjson window "$window" \
  '{version: $version,
    app: {windows: [$window]},
    plugins: {updater: {pubkey: $pubkey, endpoints: [$endpoint], dangerousInsecureTransportProtocol: true}},
    bundle: {createUpdaterArtifacts: true}}' > "$out/config.json"
rm -rf target/release/bundle
(cd desktop/app && npx --yes @tauri-apps/cli@2.13.1 build --bundles "$installer" --config "$(cygpath -w "$out/config.json")" -- --locked "${quick[@]}")
cp target/release/bundle/"$installer"/* "$out/"

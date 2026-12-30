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

scripts/desktop-test-build.sh 0.2.0 "$installer" "$pubkey" "$base/latest.json" "$work/new/$installer"
scripts/desktop-test-build.sh 0.1.0 "$installer" "$pubkey" "$base/latest.json" "$work/old/$installer"

mkdir "$work/playwright"
(cd "$work/playwright" && npm install --silent --no-save playwright-core@1.57.0)
cp "$root/scripts/update-test.mjs" "$work/playwright/"
node "$work/playwright/update-test.mjs" "$installer" "$(cygpath -w "$work")" "$port"

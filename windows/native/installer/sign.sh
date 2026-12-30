#!/usr/bin/env bash
set -euo pipefail

version="${1:?version, such as 0.1}"
installer="${2:?installer}"
npx --yes @tauri-apps/cli@2.13.1 signer sign --app-version "$version.0" "$installer" > /dev/null
test -s "$installer.sig"

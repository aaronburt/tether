#!/usr/bin/env bash
set -euo pipefail

version="$1"
base="$2"
files="$3"

entry() {
  local found=("$files"/$1)
  jq -n --arg url "$base/$(basename "${found[0]}")" --rawfile signature "${found[0]}.sig" '{url: $url, signature: $signature}'
}

nsis="$(entry 'nsis/*.exe')"
msi="$(entry 'msi/*.msi')"

jq -n --arg version "$version" --argjson nsis "$nsis" --argjson msi "$msi" \
  '{version: $version, platforms: {"windows-x86_64-nsis": $nsis, "windows-x86_64-msi": $msi, "windows-x86_64": $nsis}}'

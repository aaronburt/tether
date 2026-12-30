#!/usr/bin/env bash
set -euo pipefail

version="${1:?version, such as 0.1}"
url="${2:?address of the installer}"
signature="${3:?signature file}"
jq -n --arg version "$version.0" --arg url "$url" --rawfile signature "$signature" \
  '{version: $version, platforms: {"windows-x86_64-nsis": {url: $url, signature: $signature}}}'

#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
revision=$(<reactor-revision)
target=.reactor
if [[ -f $target/.fetched && $(<$target/.fetched) == "$revision" ]]; then
  exit 0
fi
rm -rf "$target"
git init --quiet "$target"
git -C "$target" fetch --quiet --depth 1 https://github.com/microsoft/windows-rs "$revision"
git -C "$target" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
printf '%s' "$revision" > "$target/.fetched"

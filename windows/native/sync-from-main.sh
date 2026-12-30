#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

from=$(<windows/native/synced-with-commit)
to=$(git rev-parse "${1:-origin/main}")
version=$(git tag --merged "$to" --list 'desktop-v*' --sort=-v:refname | head -1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [[ $from == "$to" ]]; then
  echo "Already up to date with ${to:0:9}."
  exit 0
fi

conflicts=0
while read -r source; do
  name=$(basename "$source")
  target=windows/native/engine/src/${name/#main.rs/lib.rs}
  if [[ ! -f $target ]]; then
    echo "by hand  $source has no counterpart in the native app"
    continue
  fi
  git show "$from:$source" > "$work/before" 2>/dev/null || : > "$work/before"
  git show "$to:$source" > "$work/after" 2>/dev/null || : > "$work/after"
  if git merge-file -L native -L "before" -L "main" "$target" "$work/before" "$work/after"; then
    echo "merged   $target"
  else
    echo "conflict $target"
    conflicts=1
  fi
done < <(git diff --name-only "$from" "$to" -- desktop/app/src)

echo
echo "Screens changed in the current app, to repeat in windows/native/app and windows/native/engine/src/ui:"
git diff --stat "$from" "$to" -- desktop/app/ui

echo "$to" > windows/native/synced-with-commit
if [[ -n $version ]]; then
  printf '%s' "${version#desktop-v}" > windows/native/synced-with-version
fi
exit "$conflicts"

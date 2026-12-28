#!/usr/bin/env bash
set -euo pipefail

version="$1"
files="$2"
tag="desktop-v$version"
feed=desktop-updates
here="$(dirname "$0")"

if ! gh release view "$tag" > /dev/null 2>&1; then
  assets=("$files"/nsis/*.exe "$files"/msi/*.msi)
  if compgen -G "$files/nsis/*.sig" > /dev/null; then
    "$here/update-manifest.sh" "$version.0" "https://github.com/$GH_REPO/releases/download/$tag" "$files" > latest.json
    assets+=(latest.json)
  fi
  gh release create "$tag" "${assets[@]}" --target "$GITHUB_SHA" --title "Tether for Windows $version" --generate-notes
fi

if ! gh release download "$tag" --pattern latest.json --output latest.json --clobber; then
  echo "::warning::$tag has no update manifest, so installed apps will not be offered it"
  exit 0
fi
gh release view "$feed" > /dev/null 2>&1 ||
  gh release create "$feed" --target "$GITHUB_SHA" --prerelease --latest=false --title "Windows update feed" \
    --notes "Installed Windows apps read latest.json from here. Download the app from the newest Tether for Windows release."
gh release upload "$feed" latest.json --clobber

#!/usr/bin/env bash
set -euo pipefail

version="$1"
files="$2"
tag="native-v$version"
feed=native-updates
installer="tether-native-$version-setup.exe"
here="$(dirname "$0")"

if ! gh release view "$tag" > /dev/null 2>&1; then
  assets=("$files/$installer")
  if [ -f "$files/$installer.sig" ]; then
    "$here/../windows/native/installer/manifest.sh" "$version" \
      "https://github.com/$GH_REPO/releases/download/$tag/$installer" "$files/$installer.sig" > latest.json
    assets+=(latest.json)
  fi
  gh release create "$tag" "${assets[@]}" --target "$GITHUB_SHA" --latest=false --title "Tether for Windows $version (native)" \
    --notes "The Windows app to install. Guide: https://github.com/$GH_REPO/tree/main/windows/native#install. If you have the previous one, which is no longer updated, move to this one: https://github.com/$GH_REPO/tree/main/windows/native#move-from-the-previous-app"
fi

if ! gh release download "$tag" --pattern latest.json --output latest.json --clobber; then
  echo "::warning::$tag has no update manifest, so installed apps will not be offered it"
  exit 0
fi
gh release view "$feed" > /dev/null 2>&1 ||
  gh release create "$feed" --target "$GITHUB_SHA" --prerelease --latest=false --title "Native Windows update feed" \
    --notes "Installed copies of the native Windows app read latest.json from here. Download the app from the newest release whose title ends in (native)."
gh release upload "$feed" latest.json --clobber

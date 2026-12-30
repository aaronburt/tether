#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:?version, such as 0.1}"
edition="${TETHER_EDITION:-beside}"
work=target/installer
case "$edition" in
  beside) installer=$work/tether-native-$version-setup.exe ;;
  replacing) installer=$work/Tether_$version.0_x64-setup.exe ;;
  *) echo "there is no edition $edition" >&2; exit 1 ;;
esac
files=$work/files

if ! command -v makensis > /dev/null; then
  if [[ ! -x $work/nsis-3.11/makensis.exe ]]; then
    mkdir -p "$work"
    curl --fail --silent --show-error --location --retry 5 --output "$work/nsis.zip" \
      https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip
    echo "c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1  $work/nsis.zip" | sha256sum --check --quiet
    "$SYSTEMROOT/System32/tar.exe" -xf "$work/nsis.zip" -C "$work"
  fi
  PATH="$PWD/$work/nsis-3.11:$PATH"
fi

rm -rf "$files"
mkdir -p "$files"
for path in target/release/*; do
  case "$(basename "$path")" in
    build|deps|examples|incremental|*.d|*.pdb|*.lib|*.exp) ;;
    *) cp -r "$path" "$files/" ;;
  esac
done

if [[ $edition == replacing ]]; then
  mv "$files/tether-native.exe" "$files/tether-desktop.exe"
fi

makensis -V2 -WX -NOCD "-DVERSION=$version" "-DEDITION=$edition" "-DCOMPRESSOR=${COMPRESSOR:-/SOLID lzma}" "-DFILES=$files" "-DOUT=$installer" installer/installer.nsi
echo "$installer"

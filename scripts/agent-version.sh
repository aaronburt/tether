#!/usr/bin/env bash
set -euo pipefail

version="$(sed -n 's/^version: "\(.*\)"$/\1/p' homeassistant/tether/config.yaml)"
[ -n "$version" ]

tag="homeassistant-v$version"
release=true
if git rev-parse -q --verify "refs/tags/$tag" > /dev/null; then
  release=false
  if ! git diff --quiet "$tag" HEAD -- agent ':(exclude)agent/README.md' ':(exclude)agent/tests' \
    core ':(exclude)core/tests' desktop/link/Cargo.toml desktop/link/src Cargo.toml Cargo.lock; then
    echo "::error::The Home Assistant app changed: raise version in homeassistant/tether/config.yaml" >&2
    exit 1
  fi
fi

echo "agent_version=$version"
echo "agent_release=$release"

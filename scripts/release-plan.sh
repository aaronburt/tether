#!/usr/bin/env bash
set -euo pipefail

major="${VERSION_MAJOR:?}"
head="$(git rev-parse HEAD)"

plan() {
  local name="$1"
  shift
  local minor last release=false
  minor="$(git tag --list "$name-v$major.*" | sed "s/^$name-v$major\.//" | grep -E '^[0-9]+$' | sort -n | tail -1 || true)"
  last="$(git tag --list "$name-v*" --sort=-v:refname | head -1)"
  if [ -z "$last" ]; then
    release=true
  elif git merge-base --is-ancestor "$last" "$head" && ! git diff --quiet "$last" "$head" -- "$@"; then
    release=true
  fi
  echo "${name}_version=$major.$((${minor:-0} + 1))"
  echo "${name}_code=$((major * 10000 + ${minor:-0} + 1))"
  echo "${name}_release=$release"
}

shared=(core Cargo.toml Cargo.lock ':(exclude)core/tests')

plan desktop "${shared[@]}" desktop/app desktop/link/Cargo.toml desktop/link/src ':(exclude)desktop/link/src/bin'
plan native core ':(exclude)core/tests' Cargo.toml desktop/link/Cargo.toml desktop/link/src ':(exclude)desktop/link/src/bin' \
  credits windows/native ':(exclude)windows/native/README.md' ':(exclude)windows/native/check' ':(exclude)windows/native/stage' ':(exclude)windows/native/sync-from-main.sh'
plan android "${shared[@]}" credits android ':(exclude)android/README.md' ':(exclude)android/app/src/androidTest'
plan relay "${shared[@]}" ':(exclude)core/src/message.rs' ':(exclude)core/src/phone.rs' server ':(exclude)server/tests' ':(exclude)server/README.md' ':(exclude)server/compose.yaml'

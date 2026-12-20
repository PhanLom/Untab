#!/usr/bin/env bash
# Writes the version of this build into Cargo.toml and Cargo.lock.
# Usage: scripts/set-version.sh 0.1.42
set -euo pipefail

version=$1
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "bad version: $version" >&2; exit 1; }

sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
sed -i "/^name = \"untab\"$/{n;s/^version = \".*\"/version = \"$version\"/}" Cargo.lock
grep -q "^version = \"$version\"" Cargo.toml
grep -A1 '^name = "untab"$' Cargo.lock | grep -q "\"$version\""

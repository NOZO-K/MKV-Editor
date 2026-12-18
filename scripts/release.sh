#!/usr/bin/env bash
# Version helpers for the release workflow. The version of a release is its tag: the sources only
# hold a placeholder, which the workflow replaces before building.
#   release.sh version             prints the version written in Cargo.toml
#   release.sh next LEVEL          prints the version after the latest tag (patch | minor | major)
#   release.sh set X.Y.Z           writes that version in Cargo.toml and Cargo.lock
set -euo pipefail
cd "$(dirname "$0")/.."

die() {
  echo "error: $*" >&2
  exit 1
}

# The single place where the version is written. (CR: Windows checkouts.)
version() {
  tr -d '\r' < Cargo.toml | sed -n '/^\[workspace\.package\]/,/^$/s/^version = "\(.*\)"/\1/p'
}

next() {
  local latest major minor patch
  latest=$(git tag --list 'v*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sed 's/^v//' | sort -t. -k1,1n -k2,2n -k3,3n | tail -1 || true)
  IFS=. read -r major minor patch <<< "${latest:-0.0.0}"
  case "$1" in
    major) echo "$((major + 1)).0.0" ;;
    minor) echo "$major.$((minor + 1)).0" ;;
    patch) echo "$major.$minor.$((patch + 1))" ;;
    *) die "usage: release.sh next patch | minor | major" ;;
  esac
}

set_version() {
  [[ $1 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: release.sh set X.Y.Z"
  NEW=$1 perl -0pi -e 's/(\[workspace\.package\][^\[]*?\nversion = ")[^"]*/$1$ENV{NEW}/' Cargo.toml
  [ "$(version)" = "$1" ] || die "could not write the version in Cargo.toml"
  cargo update --workspace --quiet # the lock file records the version too
}

case "${1:-}" in
  version) version ;;
  next) next "${2:-}" ;;
  set) set_version "${2:-}" ;;
  *) die "usage: release.sh version | next patch|minor|major | set X.Y.Z" ;;
esac

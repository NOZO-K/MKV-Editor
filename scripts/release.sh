#!/usr/bin/env bash
# Version and changelog helpers, used by the workflows and by hand.
#   release.sh version         prints the version
#   release.sh notes           prints what CHANGELOG.md says about it
#   release.sh check [TAG]     the changelog describes the version, and TAG (vX.Y.Z) matches it
#   release.sh prepare X.Y.Z   sets a new version and moves "Unreleased" under it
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

# The lines under the "## [x]" heading of the changelog.
section() {
  tr -d '\r' < CHANGELOG.md |
    awk -v heading="## [$1]" 'index($0, "## [") == 1 { on = index($0, heading) == 1; next } on'
}

check() {
  local v
  v=$(version)
  [ -n "$v" ] || die "no version in Cargo.toml"
  section "$v" | grep -q '[^[:space:]]' || die "CHANGELOG.md has nothing under '## [$v]'"
  if [ $# -gt 0 ] && [ "$1" != "v$v" ]; then
    die "tag $1 does not match version $v"
  fi
  echo "version $v is ready"
}

prepare() {
  local new=$1
  [[ $new =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: release.sh prepare X.Y.Z"
  [ "$new" != "$(version)" ] || die "the version is already $new"
  section Unreleased | grep -q '[^[:space:]]' || die "CHANGELOG.md has nothing under '## [Unreleased]'"
  NEW=$new perl -0pi -e 's/(\[workspace\.package\][^\[]*?\nversion = ")[^"]*/$1$ENV{NEW}/' Cargo.toml
  NEW=$new DAY=$(date +%F) perl -pi -e 's/^## \[Unreleased\]/## [Unreleased]\n\n## [$ENV{NEW}] - $ENV{DAY}/' CHANGELOG.md
  cargo update --workspace --offline --quiet # the lock file records the version too
  check
}

case "${1:-}" in
  version) version ;;
  notes) section "$(version)" ;;
  check) shift; check "$@" ;;
  prepare) prepare "${2:-}" ;;
  *) die "usage: release.sh version | notes | check [TAG] | prepare X.Y.Z" ;;
esac

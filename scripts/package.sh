#!/usr/bin/env bash
# Builds the programs for one system and archives them, with their licenses, in dist/.
#   package.sh macos | linux | windows
set -euo pipefail
cd "$(dirname "$0")/.."

case "${1:-}" in
  macos) platform=macos-universal targets=(aarch64-apple-darwin x86_64-apple-darwin) exe="" ;;
  linux) platform=linux-x86_64 targets=(x86_64-unknown-linux-gnu) exe="" ;;
  windows)
    platform=windows-x86_64 targets=(x86_64-pc-windows-msvc) exe=".exe"
    export RUSTFLAGS="-C target-feature=+crt-static" # no Visual C++ runtime to install
    ;;
  *) echo "usage: package.sh macos | linux | windows" >&2; exit 1 ;;
esac

name="mkv-editor-$(scripts/release.sh version)-$platform"
stage="dist/stage/$name"
rm -rf "$stage"
mkdir -p "$stage"

for target in "${targets[@]}"; do
  cargo build --release --locked --target "$target" -p mkv-editor -p mkvsub
done
for program in mkv-editor mkvsub; do
  if [ "$1" = macos ]; then
    # One file for both Apple silicon and Intel.
    lipo -create -output "$stage/$program" "target/${targets[0]}/release/$program" "target/${targets[1]}/release/$program"
  else
    cp "target/${targets[0]}/release/$program$exe" "$stage/"
  fi
done
cp LICENSE README.md CHANGELOG.md "$stage/"
"$(command -v python3 || command -v python)" -I scripts/third_party.py "${targets[0]}" > "$stage/THIRD-PARTY.txt"

cd dist/stage
if [ "$1" = windows ]; then
  rm -f "../$name.zip"
  7z a "../$name.zip" "$name" > /dev/null
else
  tar -czf "../$name.tar.gz" "$name"
fi

#!/bin/sh
# Builds dist/Grinkeeper.app and a disk image.
# Usage: packaging/macos/build.sh <rust target> <arch name>
set -eu
cd "$(dirname "$0")/../.."
target=$1
arch=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/Grinkeeper.app

export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked --target "$target"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$target/release/grinkeeper" "$app/Contents/MacOS/"
cp assets/icon.icns LICENSE "$app/Contents/Resources/"
# The bundle version may contain only numbers.
sed -e "s/@VERSION@/$version/" -e "s/@NUMERIC_VERSION@/${version%%-*}/" \
    packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname Grinkeeper \
    -srcfolder "$staging" "dist/grinkeeper-$version-macos-$arch.dmg"

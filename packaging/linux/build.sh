#!/bin/sh
# Builds the .deb, .rpm, .tar.gz and AppImage packages in dist/.
# Needs cargo-deb and cargo-generate-rpm.
set -eu
cd "$(dirname "$0")/../.."
id=io.github.paweljelonek.grinkeeper
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
machine=$(uname -m)
case $machine in
    x86_64)
        arch=x86_64
        tool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
        runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
        ;;
    aarch64)
        arch=arm64
        tool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
        runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
        ;;
    *) echo "unsupported machine: $machine" >&2; exit 1 ;;
esac
name=grinkeeper-$version-linux-$arch
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p dist

cargo build --release --locked
# A tilde sorts a preview before the final version.
cargo deb --no-build --deb-version "$(echo "$version" | sed 's/-/~/')-1" \
    --output "dist/$name.deb"
cargo generate-rpm --output "dist/$name.rpm"

root=$work/$name
install -Dm755 target/release/grinkeeper "$root/bin/grinkeeper"
install -Dm644 "packaging/linux/$id.desktop" "$root/share/applications/$id.desktop"
install -Dm644 assets/icon.svg "$root/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 assets/icon-256.png "$root/share/icons/hicolor/256x256/apps/$id.png"
install -Dm644 LICENSE "$root/share/licenses/grinkeeper/LICENSE"
tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

appdir=$work/AppDir
mkdir "$appdir"
cp -r "$root" "$appdir/usr"
cp "packaging/linux/$id.desktop" assets/icon-256.png "$appdir/"
mv "$appdir/icon-256.png" "$appdir/$id.png"
ln -s "$id.png" "$appdir/.DirIcon"
ln -s usr/bin/grinkeeper "$appdir/AppRun"

fetch() {
    curl -fsSL --retry 3 -o "$3" "https://github.com/AppImage/$1"
    echo "$2  $3" | sha256sum --check --quiet
}
fetch "appimagetool/releases/download/1.9.1/appimagetool-$machine.AppImage" \
    "$tool_sum" "$work/appimagetool"
fetch "type2-runtime/releases/download/20251108/runtime-$machine" \
    "$runtime_sum" "$work/runtime"
chmod +x "$work/appimagetool"
ARCH=$machine APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream \
    --runtime-file "$work/runtime" "$appdir" "dist/$name.AppImage"

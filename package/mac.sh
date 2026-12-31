#!/bin/bash
# Makes Ferrovis.app and a zip of it to hand out: package/mac.sh
#
# The result is in target/package. It runs on the kind of Mac that it is built
# on. For Intel Macs as well, first run
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
# and it is built for both.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The oldest macOS that Rust's own library runs on.
export MACOSX_DEPLOYMENT_TARGET=11.0
# Messages of errors name source files. Not with your home folder in front, which has
# your name in it.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"

targets=()
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    if rustup target list --installed | grep -qx "$target"; then
        targets+=("$target")
    fi
done
case ${#targets[@]} in
    0) echo "No target for macOS is installed" >&2; exit 1 ;;
    1) kind=$([[ ${targets[0]} == aarch64* ]] && echo apple-silicon || echo intel) ;;
    *) kind=universal ;;
esac

programs=()
for target in "${targets[@]}"; do
    cargo build --release --locked --target "$target"
    programs+=("target/$target/release/ferrovis")
done

name="Ferrovis-$version-mac-$kind"
out="target/package/$name"
app="$out/Ferrovis.app"
rm -rf "$out" "$out.zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${programs[@]}" -output "$app/Contents/MacOS/Ferrovis"
strip -x "$app/Contents/MacOS/Ferrovis"
if grep -qaF "$HOME/" "$app/Contents/MacOS/Ferrovis"; then
    echo "The program has the path of your home folder in it" >&2
    exit 1
fi
cp icon/icon.icns "$app/Contents/Resources/Ferrovis.icns"
sed "s/VERSION/$version/g" package/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

cp LICENSE "$app/Contents/Resources/License.txt"
python3 package/licenses.py "${targets[0]}" "$app/Contents/Resources/Libraries.txt"
# Also beside the app, where they are seen.
mkdir "$out/Licenses"
cp "$app/Contents/Resources/"*.txt "$out/Licenses"

# Without an Apple certificate. It keeps the app whole, but macOS still asks before
# it opens one that was downloaded.
codesign --force --sign - "$app"
codesign --verify --strict "$app"

ditto -c -k --norsrc --keepParent "$out" "$out.zip"
echo "$out.zip ($(du -h "$out.zip" | cut -f1 | tr -d ' '))"

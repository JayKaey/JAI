#!/bin/sh
# Assembles JAI.app from a built binary and ad-hoc signs it (run on macOS, from the repo root).
# usage: ios/bundle.sh <binary> <out dir> [libraries]        e.g. ios/bundle.sh target/aarch64-apple-ios/release/jai build/device
# (libraries: the folder ios/libraries.sh filled, for J.A.I. inside the app.)
# J.A.I. on the PC signs it anew for the phone it goes to (src/iphone_app.rs), so the ad-hoc signature only has to make the
# bundle structurally valid, and lets the simulator run it.
set -eu
bin="$1"; out="$2"; libraries="${3:-}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ios/Cargo.toml | head -n 1)
app="$out/JAI.app"
rm -rf "$app"; mkdir -p "$app"
cp "$bin" "$app/jai"
sed "s/@VERSION@/$version/g" ios/Info.plist > "$app/Info.plist"
# The icon: an iPhone looks for AppIcon60x60@2x and @3x, an iPad for AppIcon76x76@2x~ipad and AppIcon83.5x83.5@2x~ipad.
for size in "120 60x60@2x" "180 60x60@3x" "152 76x76@2x~ipad" "167 83.5x83.5@2x~ipad"; do
  set -- $size
  sips -z "$1" "$1" os/phone/res/mipmap/jai.png --out "$app/AppIcon$2.png" >/dev/null
done
printf 'APPL????' > "$app/PkgInfo"
# (His faces for the app's own pages: Info.plist names them.)
for face in Barlow-Medium Michroma-Regular Oxanium-SemiBold; do cp "assets/fonts/$face.ttf" "$app/"; done
if [ -n "$libraries" ]; then
  mkdir -p "$app/Frameworks"
  cp -R "$libraries"/*.framework "$app/Frameworks/"
fi
# (His own alarm sounds, worked out here. The phone finds them by their files' names.)
mkdir -p build/tones
rustc --edition 2021 -O ios/tones.rs -o build/tones/make
build/tones/make build/tones
for tone in build/tones/*.wav; do afconvert -f caff -d ima4 "$tone" "$app/$(basename "$tone" .wav).caf"; done
ios/clock.sh "$app" "$version"
codesign -s - --force --deep "$app"
echo "$app ($version)"

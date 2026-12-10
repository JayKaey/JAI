#!/bin/sh
# Assembles JAI.app from a built binary and ad-hoc signs it (run on macOS, from the repo root).
# usage: ios/bundle.sh <binary> <out dir>        e.g. ios/bundle.sh target/aarch64-apple-ios/release/jai build/device
# AltStore, SideStore and Sideloadly re-sign the app with Sir's Apple ID, so the ad-hoc signature only
# has to make the bundle structurally valid (and lets the simulator run it).
set -eu
bin="$1"; out="$2"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ios/Cargo.toml | head -n 1)
app="$out/JAI.app"
rm -rf "$app"; mkdir -p "$app"
cp "$bin" "$app/jai"
sed "s/@VERSION@/$version/g" ios/Info.plist > "$app/Info.plist"
for f in Michroma-Regular Oxanium-Light Oxanium-SemiBold Barlow-Medium Barlow-SemiBold ShareTechMono-Regular; do
  cp "assets/fonts/$f.ttf" "$app/"
done
# iOS looks for AppIcon60x60@2x.png and @3x.png.
sips -z 120 120 os/phone/res/mipmap/jai.png --out "$app/AppIcon60x60@2x.png" >/dev/null
sips -z 180 180 os/phone/res/mipmap/jai.png --out "$app/AppIcon60x60@3x.png" >/dev/null
printf 'APPL????' > "$app/PkgInfo"
codesign -s - --force --deep "$app"
echo "$app ($version)"

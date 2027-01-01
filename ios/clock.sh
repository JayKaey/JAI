#!/bin/sh
# His clock for a JAI.app (run on macOS, from the repo root; ios/bundle.sh does): the app's line to Apple's alarms (ios/clock/Clock.swift,
# a framework the app opens where the phone has such alarms) and what a timer shows on the lock screen (Live.swift, an extension). They are
# Swift, since Apple gives its alarms to nothing else.        usage: ios/clock.sh <JAI.app> <version>
set -eu
app="$1"; version="$2"
case "$(xcrun vtool -show-build "$app/jai" | awk '/platform/ { print $2; exit }')" in
  *SIMULATOR*) sdk=iphonesimulator; kind=-simulator; platform=iPhoneSimulator ;;
  *) sdk=iphoneos; kind=; platform=iPhoneOS ;;
esac
swift() { xcrun --sdk $sdk swiftc -target "arm64-apple-ios26.0$kind" -swift-version 5 -O -whole-module-optimization -parse-as-library -module-cache-path build/swift "$@"; }
# about <file> <id> <program> <type> [more]: what iOS reads of a part.
about() {
  cat > "$1" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>io.github.jaykaey.jai.$2</string>
  <key>CFBundleExecutable</key><string>$3</string>
  <key>CFBundleName</key><string>$3</string>
  <key>CFBundleDisplayName</key><string>J.A.I.</string>
  <key>CFBundlePackageType</key><string>$4</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleSupportedPlatforms</key><array><string>$platform</string></array>
  <key>MinimumOSVersion</key><string>26.0</string>
  <key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
  ${5:-}
</dict></plist>
EOF
}
clock="$app/Frameworks/JaiClock.framework"; live="$app/PlugIns/JaiLive.appex"
mkdir -p "$clock" "$live"
swift -emit-library -module-name JaiClock -Xlinker -install_name -Xlinker @rpath/JaiClock.framework/JaiClock -o "$clock/JaiClock" ios/clock/Clock.swift ios/clock/Jai.swift
about "$clock/Info.plist" clock JaiClock FMWK
swift -application-extension -module-name JaiLive -Xlinker -e -Xlinker _NSExtensionMain -o "$live/JaiLive" ios/clock/Live.swift ios/clock/Jai.swift
about "$live/Info.plist" live JaiLive 'XPC!' '<key>NSExtension</key><dict><key>NSExtensionPointIdentifier</key><string>com.apple.widgetkit-extension</string></dict>'

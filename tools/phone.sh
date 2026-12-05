#!/usr/bin/env bash
# Builds J.A.I.'s Android app: <target>/phone/JAI.apk.
#
#   export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.3.13750724
#   tools/phone.sh              a phone (arm64-v8a)
#   tools/phone.sh x86_64       the emulator on a PC
#
# Needs the NDK, the SDK's build-tools and a platform (aapt, aapt2, d8, zipalign, apksigner,
# android.jar) and a JDK (javac, keytool). The app is signed with Android's debug key unless
# JAI_KEYSTORE names another (JAI_KEYSTORE_PASS, JAI_KEY_ALIAS): Android replaces an installed
# app only with one signed by the same key.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/phone-env.sh

abis=("$@")
[ ${#abis[@]} -gt 0 ] || abis=(arm64-v8a)
tools="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)"
platform="$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)/android.jar"
ndk="$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*)"
target="${CARGO_TARGET_DIR:-target}"
out="$target/phone"
rm -rf "$out"
mkdir -p "$out/classes" "$out/apk"

# His engine (llama.cpp's server) as llama.cpp publishes it for Android: Android lets an app start
# a program only from the folder it unpacks the app's libraries into, so it rides there, named as
# a library. (There is none for x86_64: the emulator runs him without his language model.)
engine_url=https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-android-arm64.tar.gz
engine_sha=5d63f9a6669b24fea23a592bd49e840522c82895ed9830b4da4187d3a42113f6
engine() {
    local archive="$target/phone-engine.tar.gz" into="$1" name
    if ! echo "$engine_sha  $archive" | sha256sum -c --status 2>/dev/null; then
        curl -fL --retry 3 -o "$archive" "$engine_url"
        echo "$engine_sha  $archive" | sha256sum -c --status || { echo "phone: the engine's archive is not the published one" >&2; exit 1; }
    fi
    rm -rf "$out/engine"
    mkdir -p "$out/engine"
    tar -xzf "$archive" -C "$out/engine" --strip-components=1
    cp "$out/engine/llama-server" "$into/libllama-server.so"
    for name in libllama-server-impl.so libllama-common.so libllama.so libmtmd.so libggml.so libggml-base.so; do
        cp "$out/engine/$name" "$into/"
    done
    cp "$out/engine"/libggml-cpu-*.so "$into/"
    "$ndk/bin/llvm-strip" --strip-unneeded "$into"/lib*.so
    rm -rf "$out/engine"
}

# All of him is libjai.so, one per processor, beside the C++ runtime it links.
for abi in "${abis[@]}"; do
    case "$abi" in
        arm64-v8a) triple=aarch64-linux-android ;;
        x86_64) triple=x86_64-linux-android ;;
        *) echo "phone: no such processor: $abi (arm64-v8a, x86_64)" >&2; exit 2 ;;
    esac
    cargo rustc --release --lib --crate-type cdylib --no-default-features --target "$triple"
    lib="$out/apk/lib/$abi"
    mkdir -p "$lib"
    cp "$target/$triple/release/libjai.so" "$ndk/sysroot/usr/lib/$triple/libc++_shared.so" "$lib/"
    "$ndk/bin/llvm-strip" --strip-unneeded "$lib/libjai.so"
    [ "$abi" != arm64-v8a ] || engine "$lib"
done

# The two classes Android itself starts (os/phone/java).
javac -Xlint:-options --release 8 -cp "$platform" -d "$out/classes" os/phone/java/io/github/jaykaey/jai/*.java
"$tools/d8" --release --min-api "$JAI_ANDROID_API" --lib "$platform" --output "$out/apk" $(find "$out/classes" -name '*.class')

# The manifest and the icon, then everything else beside them.
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
IFS=. read -r major minor patch <<<"$version"
"$tools/aapt2" compile --dir os/phone/res -o "$out/res.zip"
"$tools/aapt2" link -o "$out/unaligned.apk" -I "$platform" --manifest os/phone/AndroidManifest.xml \
    --version-name "$version" --version-code $((major * 10000 + minor * 100 + patch)) "$out/res.zip"
(cd "$out/apk" && "$tools/aapt" add ../unaligned.apk classes.dex lib/*/*.so >/dev/null)
"$tools/zipalign" -f -p 4 "$out/unaligned.apk" "$out/aligned.apk"

keystore="${JAI_KEYSTORE:-$HOME/.android/debug.keystore}"
pass="${JAI_KEYSTORE_PASS:-android}"
alias="${JAI_KEY_ALIAS:-androiddebugkey}"
if [ ! -f "$keystore" ]; then
    mkdir -p "$(dirname "$keystore")"
    keytool -genkeypair -keystore "$keystore" -storepass "$pass" -keypass "$pass" -alias "$alias" \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$tools/apksigner" sign --ks "$keystore" --ks-pass "pass:$pass" --ks-key-alias "$alias" --out "$out/JAI.apk" "$out/aligned.apk"
rm -rf "$out/classes" "$out/apk" "$out/res.zip" "$out/unaligned.apk" "$out/aligned.apk" "$out/JAI.apk.idsig"
echo "phone: $out/JAI.apk ($(du -h "$out/JAI.apk" | cut -f1), J.A.I. $version for ${abis[*]})"

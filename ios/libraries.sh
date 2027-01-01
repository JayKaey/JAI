#!/bin/bash
# His language engine (llama.cpp's server) and his pronunciation (eSpeak NG) as libraries beside the app, for J.A.I. inside it:
# an app on an iPhone starts no programs. Run on macOS, from the repo root.
# usage: ios/libraries.sh iphoneos|iphonesimulator <out dir>        makes <out dir>/{JaiEngine,espeak-ng}.framework
set -euo pipefail
sdk="$1"; mkdir -p "$2"; out="$(cd "$2" && pwd)"; work="${TMPDIR:-/tmp}/jai-libraries-$sdk"; mkdir -p "$work"; cd "$work"
ios=17.0; root="$(xcrun --sdk "$sdk" --show-sdk-path)"
case "$sdk" in
  iphoneos) target="arm64-apple-ios$ios" ;;
  *) target="arm64-apple-ios$ios-simulator" ;;
esac
# (The versions this J.A.I. has on a PC, each checked by its sum.)
get() { curl -fsSL --retry 8 --retry-delay 5 --retry-all-errors -o "$3" "$1"; echo "$2  $3" | shasum -a 256 -c -; mkdir -p "$4"; tar -xzf "$3" -C "$4" --strip-components=1; }
get https://github.com/ggml-org/llama.cpp/archive/refs/tags/b12774.tar.gz 615a08fa4154fbc8febdb470b33d8aa48111bc8651aba95f457e7e6cc32f7aaf llama.tar.gz llama
get https://github.com/espeak-ng/espeak-ng/archive/refs/tags/1.52.0.tar.gz bb4338102ff3b49a81423da8a1a158b420124b055b60fa76cfb4b18677130a23 espeak.tar.gz espeak
# (For an iPhone CMake makes every program an app bundle, which these can't be installed as: switched off once it has said so.)
echo 'set(CMAKE_MACOSX_BUNDLE OFF)' > plain.cmake
apple=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_SYSTEM_NAME=iOS -DCMAKE_OSX_SYSROOT="$sdk" -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=$ios -DBUILD_SHARED_LIBS=OFF -DCMAKE_PROJECT_INCLUDE="$work/plain.cmake")
# One library out of many: what is named at the end is all that is seen of it from outside.
framework() { # <name> <folder of the .a files> <what it gives…>
  local name="$1" from="$2"; shift 2
  local into="$out/$name.framework"; rm -rf "$into"; mkdir -p "$into"
  local gives=(); for symbol in "$@"; do gives+=("-Wl,-exported_symbol,_$symbol"); done
  local files=(); while IFS= read -r file; do files+=("-Wl,-force_load,$file"); done < <(find "$from" -name '*.a' | sort)
  xcrun --sdk "$sdk" clang++ -target "$target" -isysroot "$root" -dynamiclib -O2 -Wl,-dead_strip "${gives[@]}" "${files[@]}" \
    -framework Foundation -framework Accelerate -install_name "@rpath/$name.framework/$name" -o "$into/$name"
  cat > "$into/Info.plist" <<X
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>io.github.jaykaey.jai.$name</string>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>MinimumOSVersion</key><string>$ios</string>
</dict></plist>
X
  ls -l "$into"
}
# (Without the graphics card: behind other apps the phone lets nobody use it.)
cmake -S llama -B engine "${apple[@]}" -DGGML_METAL=OFF -DGGML_ACCELERATE=ON -DGGML_OPENMP=OFF -DGGML_NATIVE=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_SERVER=ON -DLLAMA_BUILD_APP=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF -DLLAMA_SUBPROCESS=OFF -DLLAMA_OPENSSL=OFF > engine.txt 2>&1 || { tail -40 engine.txt; exit 1; }
cmake --build engine --target llama-server-impl > engine.txt 2>&1 || { tail -60 engine.txt; exit 1; }
# (Its function by a plain name: C++ writes its arguments into the name.)
echo 'int llama_server(int, char **); extern "C" int jai_engine(int count, char **args) { return llama_server(count, args); }' > engine/name.cpp
xcrun --sdk "$sdk" clang++ -target "$target" -isysroot "$root" -O2 -c engine/name.cpp -o engine/name.o && xcrun ar rcs engine/libname.a engine/name.o
framework JaiEngine engine jai_engine
# (It allows 160 letters for the way to its data; an app's folder may lie deeper.)
sed -i.bak -E 's/(define N_PATH_HOME_DEF +)160/\1500/' espeak/src/libespeak-ng/speech.h; grep -q 'N_PATH_HOME_DEF *500' espeak/src/libespeak-ng/speech.h
# (Apple's systems read numbers as the files hold them, and have no function that says so.)
printf '#define le16toh(x) (x)\n#define le32toh(x) (x)\n' > little.h
cmake -S espeak -B speech -DCMAKE_C_FLAGS="-include $work/little.h" "${apple[@]}" -DUSE_ASYNC=OFF -DUSE_MBROLA=OFF -DUSE_LIBSONIC=OFF -DUSE_LIBPCAUDIO=OFF -DUSE_KLATT=OFF -DUSE_SPEECHPLAYER=OFF > speech.txt 2>&1 || { tail -40 speech.txt; exit 1; }
cmake --build speech --target espeak-ng > speech.txt 2>&1 || { tail -60 speech.txt; exit 1; }
framework espeak-ng speech espeak_Initialize espeak_SetVoiceByName espeak_TextToPhonemes
# (Its data is made by the program itself, so by a build for this Mac.)
cmake -S espeak -B data -G Ninja -DCMAKE_C_FLAGS="-include $work/little.h" -DCMAKE_BUILD_TYPE=Release -DUSE_ASYNC=OFF -DUSE_MBROLA=OFF -DUSE_LIBSONIC=OFF -DUSE_LIBPCAUDIO=OFF > data.txt 2>&1 && cmake --build data > data.txt 2>&1 || { tail -40 data.txt; exit 1; }
cp -R data/espeak-ng-data "$out/espeak-ng.framework/"

# The environment a cargo build of J.A.I. for Android needs: the NDK's compilers for the C and
# C++ parts (whisper.cpp, Opus, Oboe, SQLite, OpenH264) and for the link. Sourced, not run:
#
#   export ANDROID_NDK_HOME=/path/to/android-ndk-r27d
#   . tools/phone-env.sh
#   cargo rustc --release --lib --crate-type cdylib --no-default-features --target aarch64-linux-android
#
# Works in Git Bash on Windows and on Linux (GitHub's runners). tools/phone.sh builds the app.

JAI_ANDROID_API=29
ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_NDK_LATEST_HOME:-}}"
if [ ! -f "$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" ]; then
    echo "phone-env: ANDROID_NDK_HOME does not name an Android NDK" >&2
    return 1 2>/dev/null || exit 1
fi
_here="$(cd "$(dirname "${BASH_SOURCE:-$0}")" && pwd)"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
        _host=windows-x86_64 _exe=.exe
        ANDROID_NDK_HOME="$(cygpath -m "$ANDROID_NDK_HOME")"
        _here="$(cygpath -m "$_here")"
        # CMake and Ninja come with Visual Studio; bindgen's libclang lies beside the build.
        _vs="/c/Program Files/Microsoft Visual Studio/18/Community/Common7/IDE/CommonExtensions/Microsoft/CMake"
        export PATH="$_vs/CMake/bin:$_vs/Ninja:$PATH"
        [ -n "${LIBCLANG_PATH:-}" ] || export LIBCLANG_PATH="$_here/libclang"
        # whisper-rs-sys asks its own build script which system it is on, not which one it
        # builds for: from Windows it hands MSVC's "/utf-8" to the NDK's clang and links
        # advapi32. A given CMAKE_CXX_FLAGS replaces the first, an empty library answers the second.
        export CMAKE_CXX_FLAGS="-DNDEBUG"
        _stubs="${ANDROID_NDK_HOME%/*}/jai-stubs"
        mkdir -p "$_stubs"
        [ -f "$_stubs/libadvapi32.a" ] || "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$_host/bin/llvm-ar.exe" rcs "$_stubs/libadvapi32.a"
        _stub_flag=" -Lnative=$_stubs"
        ;;
    *)
        _host=linux-x86_64 _exe="" _stub_flag=""
        # Whisper's own bindings, as for the desktop build on Arch (the README's Linux section).
        export WHISPER_DONT_GENERATE_BINDINGS=1
        # CMake and Ninja: the system's, else the Android SDK's own.
        command -v cmake >/dev/null && command -v ninja >/dev/null || PATH="$(ls -d "${ANDROID_HOME:-}"/cmake/*/bin 2>/dev/null | tail -1):$PATH"
        ;;
esac
export ANDROID_NDK_HOME ANDROID_NDK_ROOT="$ANDROID_NDK_HOME" JAI_ANDROID_API CMAKE_GENERATOR=Ninja
_bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$_host/bin"
# (bindgen's libclang is not the NDK's: clang's own headers, stdbool.h among them, are named.)
_builtin="$(ls -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$_host/lib/clang/"*/include | head -1)"
for _abi in arm64-v8a:aarch64-linux-android x86_64:x86_64-linux-android; do
    _triple="${_abi#*:}"
    _t="$(echo "$_triple" | tr - _)"
    _T="$(echo "$_t" | tr a-z A-Z)"
    _target="--target=$_triple$JAI_ANDROID_API"
    export "CC_$_t=$_bin/clang$_exe" "CXX_$_t=$_bin/clang++$_exe" "AR_$_t=$_bin/llvm-ar$_exe" "RANLIB_$_t=$_bin/llvm-ranlib$_exe"
    export "CFLAGS_$_t=$_target" "CXXFLAGS_$_t=$_target"
    export "CARGO_TARGET_${_T}_LINKER=$_bin/clang$_exe" "CARGO_TARGET_${_T}_RUSTFLAGS=-Clink-arg=$_target$_stub_flag"
    export "BINDGEN_EXTRA_CLANG_ARGS_$_t=$_target --sysroot=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$_host/sysroot -isystem $_builtin"
    export "CMAKE_TOOLCHAIN_FILE_$_t=$_here/phone/${_abi%%:*}.cmake"
done
unset _here _host _exe _vs _stubs _stub_flag _bin _builtin _abi _triple _t _T _target

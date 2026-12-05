# CMake's way into the NDK for the C and C++ parts cargo builds for the phone (whisper.cpp, Opus).
# tools/phone-env.sh names this file and sets ANDROID_NDK_HOME and JAI_ANDROID_API.
set(ANDROID_ABI arm64-v8a)
set(ANDROID_PLATFORM "android-$ENV{JAI_ANDROID_API}")
include("$ENV{ANDROID_NDK_HOME}/build/cmake/android.toolchain.cmake")

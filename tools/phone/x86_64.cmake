# The same as arm64-v8a.cmake for the emulator on a PC (x86_64).
set(ANDROID_ABI x86_64)
set(ANDROID_PLATFORM "android-$ENV{JAI_ANDROID_API}")
include("$ENV{ANDROID_NDK_HOME}/build/cmake/android.toolchain.cmake")

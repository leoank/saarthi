#!/bin/sh
# Builds saarthi-core for arm64 Android into the core module's jniLibs and generates its Kotlin
# bindings into core/build/generated/uniffi. Run from the project root inside
# `nix develop .#android`; Gradle's buildCore task calls it before every build.
set -eu
cargo ndk -t arm64-v8a --platform 26 -o android/core/src/main/jniLibs build -p saarthi-core --release --lib
# The core links libtailscale.so (ADR-0016); the app loads it from beside the core.
install -m 644 "$LIBTAILSCALE_ANDROID_LIB_DIR/libtailscale.so" android/core/src/main/jniLibs/arm64-v8a/
# The terminal renderer (ADR-0054): the JNI shim with libghostty-vt linked in statically,
# and libc++ with it for the library's C++ (Highway); 16 KB pages for Android 15+.
CC="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$(ls "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" | head -1)/bin/aarch64-linux-android26-clang"
"$CC" -O2 -fPIC -shared -o android/core/src/main/jniLibs/arm64-v8a/libvtjni.so android/vt/vtjni.c \
  -I"$LIBGHOSTTY_VT_ANDROID/include" "$LIBGHOSTTY_VT_ANDROID/lib/libghostty-vt.a" \
  -lc++_static -lc++abi -lm -llog -Wl,-z,max-page-size=16384 -Wl,--gc-sections -s
# The app's monospace face (ADR-0069), from the dev shell's JetBrains Mono.
mkdir -p android/ui/src/main/res/font
for w in Regular Medium SemiBold Bold; do
  install -m 644 "$JETBRAINS_MONO/JetBrainsMono-$w.ttf" "android/ui/src/main/res/font/jetbrains_mono_$(echo $w | tr A-Z a-z).ttf"
done
# The terminal's face: its Nerd Font build, for the icons programs draw.
for w in Regular Bold; do
  install -m 644 "$JETBRAINS_MONO_NERD/JetBrainsMonoNerdFontMono-$w.ttf" "android/ui/src/main/res/font/jetbrains_mono_nerd_$(echo $w | tr A-Z a-z).ttf"
done
# The design's faces (ADR-0102): Plex Mono for everything, Anek Devanagari for the Hindi.
for w in Regular SemiBold; do
  install -m 644 "$IBM_PLEX/IBMPlexMono-$w.ttf" "android/ui/src/main/res/font/ibm_plex_mono_$(echo $w | tr A-Z a-z).ttf"
done
install -m 644 "$ANEK_DEVANAGARI" android/ui/src/main/res/font/anek_devanagari.ttf
cargo run --quiet -p uniffi-bindgen -- generate \
  --library target/aarch64-linux-android/release/libsaarthi_core.so \
  --language kotlin --no-format --out-dir android/core/build/generated/uniffi
# On arm64 eight arguments go into registers, and for those that do not JNA's libffi keeps too little room beside the
# copies of what is passed by value: one lies over another, and the call ends the app. No call has more, into the core
# or back from it; what needs more takes a record (`StartWith`).
if tr '\n' ' ' < android/core/build/generated/uniffi/uniffi/saarthi_core/saarthi_core.kt | grep -oE '(external fun \w+|fun callback)\([^)]*\)' |
  awk '{ n = gsub(/`:/, "&"); if (n > 8) { print n " arguments: " $0; bad = 1 } } END { exit !bad }'; then
  echo "a call between the app and the core has more than 8 arguments, its handle among them" >&2
  exit 1
fi

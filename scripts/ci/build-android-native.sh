#!/usr/bin/env bash
# Build the reviewed native controller adapter for the Android API-26 ABI set.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"
ndk_version=27.2.12479018
ndk="${ANDROID_HOME:?Android SDK required}/ndk/$ndk_version"
tools="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
test "$(uname -s)" = Linux
test -x "$tools/llvm-readelf"
test -x "$tools/llvm-ar"
test -f "$ndk/source.properties"
grep -Eq "^Pkg.Revision[[:space:]]*=[[:space:]]*$ndk_version[[:space:]]*$" "$ndk/source.properties"
crate="$root/apps/mobile/android/native"
out="$root/build/android-native"
target_dir="$root/build/android-native-target"
mkdir -p "$out"
# Compile and execute the same converter used by the JNI decoder path.
mkdir -p "$target_dir"
cc -std=c11 -O2 -Wall -Wextra -Werror "$crate/video_convert_test.c" -o "$target_dir/video-convert-test"
"$target_dir/video-convert-test"
for pair in 'armeabi-v7a armv7-linux-androideabi armv7a-linux-androideabi' 'arm64-v8a aarch64-linux-android aarch64-linux-android' 'x86 i686-linux-android i686-linux-android' 'x86_64 x86_64-linux-android x86_64-linux-android'; do
    read -r abi target clang_target <<< "$pair"
    compiler="$tools/${clang_target}26-clang"
    test -x "$compiler"
    rustup target add "$target"
    target_key="${target//-/_}"
    cargo_key="${target_key^^}"
    env "CC_$target_key=$compiler" "AR_$target_key=$tools/llvm-ar" \
        "CARGO_TARGET_${cargo_key}_LINKER=$compiler" \
        CARGO_INCREMENTAL=0 \
        cargo build --manifest-path "$crate/Cargo.toml" --locked --lib --release --target "$target" --target-dir "$target_dir"
    mkdir -p "$out/$abi"
    lib="$out/$abi/libremote_ex_android.so"
    "$compiler" -std=c11 -O2 -fPIC -fvisibility=hidden -shared \
        -Wl,--no-undefined -Wl,--gc-sections -Wl,--exclude-libs,ALL \
        -Wl,-z,max-page-size=16384 -Wl,-soname,libremote_ex_android.so \
        "-Wl,--version-script=$crate/exports.map" \
        "$crate/identity_jni.c" "$target_dir/$target/release/libremote_ex_android_native.a" \
        -llog -ldl -lm -landroid -latomic -o "$lib"
    "$tools/llvm-strip" --strip-unneeded "$lib"
    "$tools/llvm-readelf" --dyn-syms --wide "$lib" > "$target_dir/$abi-symbols.txt"
    grep -Fq 'Java_com_remoteex_mobile_NativeIdentity_nativePublicInfo' "$target_dir/$abi-symbols.txt"
    grep -Fq 'Java_com_remoteex_mobile_NativeIdentity_nativeProbe' "$target_dir/$abi-symbols.txt"
    grep -Fq 'Java_com_remoteex_mobile_NativeVideoView_nativeConvert' "$target_dir/$abi-symbols.txt"
    for symbol in nativeStart nativeSend nativePoll nativeStop; do
        grep -Fq "Java_com_remoteex_mobile_NativeSession_$symbol" "$target_dir/$abi-symbols.txt"
    done
    if grep -E 'GLOBAL.*DEFAULT.*[[:space:]]rex_android_' "$target_dir/$abi-symbols.txt"; then
        echo 'Internal C ABI unexpectedly exported'
        exit 1
    fi
    echo "PASS Android API 26 native identity library: $abi"
done
python3 scripts/ci/check-android-native.py --directory "$out"

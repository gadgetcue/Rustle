#!/usr/bin/env bash
# Builds the Android TV app: tv/android/apk.sh <out.apk> <ABI>...
# Needs the Rust targets, and an Android SDK and NDK (ANDROID_HOME, ANDROID_NDK_ROOT).
set -euo pipefail
cd "$(dirname "$0")/.."
out="$1"; shift
here="$PWD/android"
work="$PWD/target/apk"
rm -rf "$work"; mkdir -p "$work/lib"

# The NDK's compilers, named for the oldest Android supported (8.0). The vendored OpenSSL
# also looks for them on the path.
ndk="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64"
export PATH="$ndk/bin:$PATH"

for abi in "$@"; do
    case "$abi" in
        armeabi-v7a) target=armv7-linux-androideabi; clang=armv7a-linux-androideabi26 ;;
        arm64-v8a) target=aarch64-linux-android; clang=aarch64-linux-android26 ;;
        x86) target=i686-linux-android; clang=i686-linux-android26 ;;
        *) echo "unknown ABI $abi" >&2; exit 1 ;;
    esac
    under="${target//-/_}"
    upper="${under^^}"
    # On 32-bit processors OpenSSL would call 64-bit atomics the NDK doesn't provide;
    # this makes it use locks there.
    cflags=()
    case "$abi" in armeabi-v7a | x86) cflags=("CFLAGS_$under=-DBROKEN_CLANG_ATOMICS") ;; esac
    env "${cflags[@]}" "CC_$under=$ndk/bin/$clang-clang" \
        "CXX_$under=$ndk/bin/$clang-clang++" \
        "AR_$under=$ndk/bin/llvm-ar" \
        "RANLIB_$under=$ndk/bin/llvm-ranlib" \
        "CARGO_TARGET_${upper}_LINKER=$ndk/bin/$clang-clang" \
        "BINDGEN_EXTRA_CLANG_ARGS_$under=--target=$clang --sysroot=$ndk/sysroot" \
        cargo build --release --lib --target "$target"
    mkdir -p "$work/lib/$abi"
    cp "target/$target/release/librustle_tv.so" "$work/lib/$abi/"
done

tools="$ANDROID_HOME/build-tools/$(ls "$ANDROID_HOME/build-tools" | sort -V | tail -1)"
platform="$ANDROID_HOME/platforms/$(ls "$ANDROID_HOME/platforms" | grep -E '^android-[0-9]+$' | sort -V | tail -1)"
"$tools/aapt2" compile --dir "$here/res" -o "$work/res.zip"
"$tools/aapt2" link -I "$platform/android.jar" --manifest "$here/AndroidManifest.xml" -o "$work/unaligned.apk" "$work/res.zip"
(cd "$work" && zip -qr unaligned.apk lib)
"$tools/zipalign" -f 4 "$work/unaligned.apk" "$work/aligned.apk"

# Signed with ANDROID_KEYSTORE (password ANDROID_KEYSTORE_PASS) when given, else with a
# key made for this build alone: such a build can't be installed over an earlier one.
key="${ANDROID_KEYSTORE:-}"
pass="${ANDROID_KEYSTORE_PASS:-android}"
if [ -z "$key" ]; then
    key="$work/debug.keystore"
    keytool -genkeypair -keystore "$key" -storepass "$pass" -keypass "$pass" -alias rustle \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Rustle" >/dev/null 2>&1
fi
mkdir -p "$(dirname "$OLDPWD/$out")"
"$tools/apksigner" sign --ks "$key" --ks-pass "pass:$pass" --out "$OLDPWD/$out" "$work/aligned.apk"
ls -lh "$OLDPWD/$out"

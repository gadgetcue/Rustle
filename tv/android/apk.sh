#!/usr/bin/env bash
# Builds the Android TV app: tv/android/apk.sh <out.apk> <rust target>...
# Needs cargo-ndk, the targets, and an Android SDK and NDK (ANDROID_HOME, ANDROID_NDK_ROOT).
set -euo pipefail
cd "$(dirname "$0")/.."
out="$1"; shift
here="$PWD/android"
work="$PWD/target/apk"
rm -rf "$work"; mkdir -p "$work/lib"

# The vendored OpenSSL looks for the NDK's compilers on the path.
export PATH="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"

flags=()
for target in "$@"; do flags+=(-t "$target"); done
cargo ndk "${flags[@]}" --platform 26 -o "$work/lib" build --release --lib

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

#!/bin/bash
# Builds "target/G13-Studio-android.apk". Needs Rust, Java 17, the Android SDK (ANDROID_HOME)
# and NDK (ANDROID_NDK_HOME), and cargo-ndk (cargo install cargo-ndk).
#
# Set ANDROID_KEYSTORE (a file with a key named "g13studio") and ANDROID_KEYSTORE_PASSWORD to
# sign with your own key. Otherwise it's signed with this computer's debug key.
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add aarch64-linux-android x86_64-linux-android
cargo ndk -t arm64-v8a -t x86_64 -P 29 -o android/app/src/main/jniLibs \
    rustc --release --locked -p g13-studio --lib --crate-type cdylib
(cd android && ./gradlew --no-daemon assembleRelease)
cp android/app/build/outputs/apk/release/app-release.apk target/G13-Studio-android.apk
echo "Built $PWD/target/G13-Studio-android.apk"

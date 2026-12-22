#!/bin/bash
# Builds "target/G13 Studio.app". Run on a Mac with Rust and Apple's command line tools
# (xcode-select --install).
#
#   macos/build-app.sh               for this Mac
#   macos/build-app.sh --universal   for Apple silicon and Intel, plus a zip to share
#
# Set CODESIGN_IDENTITY to sign with your own certificate. Otherwise the app is signed
# "ad hoc", and macOS asks for its permissions again after every rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "$(uname)" != Darwin ]; then
    echo "This script has to run on a Mac." >&2
    exit 1
fi
universal=0
case "${1:-}" in
    "") ;;
    --universal) universal=1 ;;
    *) echo "Usage: $0 [--universal]" >&2; exit 2 ;;
esac

export MACOSX_DEPLOYMENT_TARGET=11.0
target="$PWD/target"
export CARGO_TARGET_DIR="$target"
app="$target/G13 Studio.app"
bin="$target/g13-studio-mac"

if [ $universal = 1 ]; then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    cargo build --release --locked -p g13-studio --target aarch64-apple-darwin
    cargo build --release --locked -p g13-studio --target x86_64-apple-darwin
    lipo -create -output "$bin" \
        "$target/aarch64-apple-darwin/release/g13-studio" "$target/x86_64-apple-darwin/release/g13-studio"
else
    cargo build --release --locked -p g13-studio
    cp "$target/release/g13-studio" "$bin"
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
mv "$bin" "$app/Contents/MacOS/g13-studio"
sed "s/@VERSION@/$version/g" macos/Info.plist > "$app/Contents/Info.plist"
cp crates/g13-studio/assets/g13studio.icns "$app/Contents/Resources/"
codesign --force --sign "${CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
echo "Built $app"

if [ $universal = 1 ]; then
    zip="$target/G13-Studio-mac.zip"
    rm -f "$zip"
    ditto -c -k --keepParent "$app" "$zip"
    echo "Built $zip"
fi

#!/bin/bash
# Builds a signed, notarised disk image for Apple silicon and Intel. See docs/RELEASE.md.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${APPLE_SIGNING_IDENTITY:?Set it to your \"Developer ID Application: …\" identity}"
: "${APPLE_API_ISSUER:?Set the App Store Connect issuer ID}"
: "${APPLE_API_KEY:?Set the App Store Connect key ID}"
: "${APPLE_API_KEY_PATH:?Set the path to the .p8 key file}"
export RUSTUP_TOOLCHAIN="stable-$(uname -m | sed s/arm64/aarch64/)-apple-darwin"

case "$APPLE_SIGNING_IDENTITY" in
  "Developer ID Application: "*) ;;
  *) echo "Other Macs only accept a Developer ID Application certificate." >&2; exit 1 ;;
esac
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target list --installed | grep -qx "$t" || { echo "Run: rustup target add $t" >&2; exit 1; }
done

pnpm install --frozen-lockfile
pnpm test
pnpm tauri build --target universal-apple-darwin --bundles app,dmg # also signs and notarises

out=target/universal-apple-darwin/release/bundle
codesign --verify --deep --strict "$out/macos/ReclaimMac.app"
spctl --assess --type execute --verbose "$out/macos/ReclaimMac.app"
xcrun stapler validate "$out/macos/ReclaimMac.app"
shasum -a 256 "$out"/dmg/*.dmg

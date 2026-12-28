# Releasing ReclaimMac

## Publish a version

1. Set the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, run `cargo check`, commit and push.
   A version with a dash, such as `1.2.0-rc-1`, becomes a pre-release.
2. Run EKLab's `release-tauri.sh ReclaimMac` on a Mac that has the Developer ID certificate. It tests, builds for Apple
   silicon, signs and notarizes the app, makes the tag, and puts the disk image on the release page.

Pushing a tag builds nothing. As a spare way, GitHub Actions (`.github/workflows/release.yml`) can build a tag when
started by hand: `gh workflow run release.yml --ref 1.1.0`. That build isn't notarized, so macOS blocks its first start
until the user chooses Open Anyway in System Settings, Privacy & Security.

## Build a universal version without publishing

This opens without a warning, and needs an Apple Developer Program membership.

1. In your Apple Developer account, create a **Developer ID Application** certificate and install it in Keychain.
2. In App Store Connect, under Users and Access, Integrations, create an API key and download the `.p8` file.
   Keep it outside this repository.
3. Add the Intel target once: `rustup target add x86_64-apple-darwin`
4. Set the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.
5. Set `APPLE_SIGNING_IDENTITY`, `APPLE_API_ISSUER`, `APPLE_API_KEY` and `APPLE_API_KEY_PATH`, then run `scripts/release.sh`.

## Check on a Mac that has never had the app

- It opens from the disk image without a security warning.
- Scan works before Full Disk Access is granted, and shows more after.
- Photos asks for permission, and deleting a test photo puts it in Recently Deleted.
- Uninstalling a test app moves it and its data to Trash.
- Removing a startup item in `/Library` asks for the administrator password.

## Notes

- macOS ties Full Disk Access and Photos permission to the signature. Local builds aren't signed with a fixed
  identity, so macOS may ask again after each rebuild.
- The app doesn't update itself yet. Tauri's updater plugin can use the GitHub releases, once they are public and
  there is a signing key that only you hold.

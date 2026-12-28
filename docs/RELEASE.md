# Releasing ReclaimMac

You need an Apple Developer Program membership. Without it, other Macs refuse to open the app.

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
- There is no automatic updating yet. It needs a place to host releases and a signing key that only you hold.
  Tauri's updater plugin covers both once those exist.

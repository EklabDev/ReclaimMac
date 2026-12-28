# ReclaimMac

A free storage cleaner for Mac, with first-class support for developers. See [PLAN.md](PLAN.md).

**Status:** phases 1 to 7 of the plan are built. Nothing is removed until you confirm it in the review sheet.
A public release still needs an Apple Developer ID certificate: see [docs/RELEASE.md](docs/RELEASE.md).

- **Developer:** build folders, `node_modules`, package caches, simulators and containers, cleaned with their own tools
- **System:** caches, logs, temporary files, mail attachments, device backups, and what makes up System Data
- **Apps:** uninstall with stored data, leftovers from removed apps, broken startup items
- **Files:** large and old files, downloads, installers, duplicates (share storage or move to Trash)
- **Photos:** similar photos, screenshots and large videos, in folders or the Photos library

```bash
pnpm install
pnpm app                        # run the app
pnpm dev                        # interface only, in a browser, with made-up data
pnpm test                       # all tests; destructive ones run only in temporary folders
pnpm tauri build --bundles app  # build ReclaimMac.app
```

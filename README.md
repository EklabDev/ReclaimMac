# ReclaimMac

A free storage cleaner for Mac, with first-class support for developers. See [PLAN.md](PLAN.md).

**Status:** phases 1 to 3 are built, plus app caches, logs and large files. Apps and Photos are design
previews. Nothing is removed until you confirm it in the review sheet.

```bash
pnpm install
pnpm app                        # run the app
pnpm dev                        # interface only, in a browser, with made-up data
pnpm test                       # all tests; destructive ones run only in temporary folders
pnpm tauri build --bundles app  # build ReclaimMac.app
```

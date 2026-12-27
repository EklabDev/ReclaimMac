# ReclaimMac

A free storage cleaner for Mac, with first-class support for developers. See [PLAN.md](PLAN.md).

**Status:** phase 1. It scans and shows storage. It can't delete anything yet.

```bash
pnpm install
pnpm app                        # run the app
pnpm dev                        # interface only, in a browser, with made-up data
pnpm test                       # scanner tests
pnpm tauri build --bundles app  # build ReclaimMac.app
```

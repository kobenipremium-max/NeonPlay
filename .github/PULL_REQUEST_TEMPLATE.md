## Summary

<!-- Briefly describe what this PR fixes or adds -->

## Area Changed

- [ ] Web Client (`PBLabs/`)
- [ ] Go Backend / Match Server (`pb-go/`)
- [ ] Android App (`pb-android-kotlin/`)
- [ ] GM Panel (`gm-panel/`)
- [ ] Ops / Docs / Tools (`ops/`, `pb-extract-tools/`, `*.md`)

## Verification

- [ ] `npm run typecheck` and `npm run test:net` pass in `PBLabs/` (if web changed)
- [ ] `go test ./internal/match/server/... ./internal/web/...` passes in `pb-go/` (if Go changed)
- [ ] No `.env`, credentials, signing keys, compiled binaries, or `PBLabs/public/assets/` included

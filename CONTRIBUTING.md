# Contributing to NeonPlay

Contributions are very welcome! Follow this workflow so your Pull Request can pass automated checks and be merged smoothly.

## 1. Local Setup

```bash
git clone https://github.com/<your-username>/NeonPlay.git
cd NeonPlay/PBLabs
cp .env.example .env.local
npm install && npm install --prefix server

# Download full game assets from GitHub Releases into PBLabs/public/assets/
npm run download -- --assets
```

## 2. Run Checks Before Opening a PR

### Web Client (`PBLabs/`)
```bash
cd PBLabs
npm run typecheck
node --experimental-strip-types --test src/game/voiceCodec.test.ts
node --experimental-strip-types --test src/gameplay/settings.test.ts
npm run test:net
npm run build:prod
```

### Go Backend (`pb-go/`)
```bash
cd pb-go
go test ./internal/match/server/... ./internal/web/...
go build ./cmd/pb-server ./cmd/pb-match
```

## 3. Pull Request Rules

1. Fork the repository and work in a topic branch (`feat/...` or `fix/...`), never directly on `main`.
2. **Never commit** `.env*` secrets, signing keys, compiled binaries, `.apk` files, or `PBLabs/public/assets/`.
3. Keep PRs focused and fill out the PR template checklist.
4. Once `ci-web`, `ci-go`, and `ci-secret-guard` are green, a maintainer can review and click **Squash and merge**.

# PB Neon — Web FPS Client, Match Server & Companion Stack

Monorepo containing the browser 3D FPS client, dedicated Go match/voice backend, Android WebView app, asset extraction tooling, GM dashboard, and deployment configurations.

## Repository Structure

| Directory | Description |
|---|---|
| `PBLabs/` | Browser WebGL (Three.js + Rapier) FPS client, lobby UI, AudioWorklet Push-to-Talk voice chat, Service Worker cache |
| `pb-go/` | Go backend (`pb-server` Auth/Game/Meta/Gateway + `pb-match` dedicated WebRTC UDP DataChannel match & `/voice` relay) |
| `pb-android-kotlin/` | Android Kotlin WebView client (`com.pbneon.app`) with disk asset cache, native gyro bridge, and mic permission handling |
| `gm-panel/` | Admin / GM web dashboard and live server health monitor |
| `ops/` | Deployment manifests, Caddy reverse proxy templates, systemd unit templates, and R2 asset publishing script |
| `pb-extract-tools/` | CLI scripts for converting and verifying game assets (models, animations, terrain, textures, audio) |
| `pb-rust/` | Experimental Rust server / WASM client workspace |
| `neon-web-next/` | Next-generation web frontend shell experiments |

## Developer Quick Start (1-Command Asset Setup)

The large binary game assets (~2.3 GB across maps, weapons, characters, UI, and audio) are hosted in **GitHub Releases** (`assets-core.zip`, `assets-maps.zip`, `assets-weapons-chars.zip`) so the git history stays fast and lightweight.

### 1. Web Client & Full Assets (`PBLabs/`)

```bash
cd PBLabs
cp .env.example .env.local
npm install

# Download and extract all game assets into PBLabs/public/assets/ from GitHub Releases
npm run download -- --assets
# (Or specify repo/tag manually: PB_ASSETS_REPO=<owner>/<repo> npm run download -- --tag v1.0.0)

npm run typecheck
npm run test:net
npm run dev
```

### 2. Go Backend (`pb-go/`)

```bash
cd pb-go
go test ./internal/match/server/... ./internal/web/...
go build -o bin/pb-server ./cmd/pb-server
go build -o bin/pb-match ./cmd/pb-match
```

### 3. Android App (`pb-android-kotlin/`)

Open `pb-android-kotlin/` in Android Studio or build with Gradle after setting `sdk.dir` in `local.properties`:

```bash
cd pb-android-kotlin
./gradlew assembleDebug
```

## License

This repository's source code is licensed under the [MIT License](LICENSE). Third-party game assets downloaded separately belong to their respective owners.


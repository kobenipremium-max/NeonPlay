# Architecture Decision Records (`pb-rust`)

## ADR-001: Full-Stack Pure Rust Port in Clean Waves
Status: accepted (2026-12-04)
Context: The live PB Neon stack spans Go (`pb-go`), TypeScript/Three.js (`PBLabs`), Node.js external bots, and an Android Kotlin WebView shell (`pb-android-kotlin`). Rewriting everything in one unstructured pass risks breaking live wire parity.
Decision: Build a standalone Cargo workspace at `E:\Private Server\PB\pb-rust` organized in five waves (`MAP.md`), keeping `pb-go`, `PBLabs`, and `pb-android-kotlin` untouched as read-only reference and golden test fixtures.
Consequences: Every wave produces runnable, tested crates; Wave 1 delivers shared protocol/ticket/config crates, `pb-match`, and a playable `pb-client` vertical slice.

## ADR-002: 100% Byte-for-Byte Wire & Schema Compatibility
Status: accepted (2026-12-04)
Context: Live PB Neon `v2.7.0` web and Android APK clients connect using `CMess`, `RSA-1360`, `matchudp` bitwise rotation + `Udp121` cipher, `HMAC-SHA256` tickets, `/match` WS, and `/internal/*` JSON endpoints.
Decision: Preserve every wire format, opcode, cipher constant, ticket format, HTTP route, status/close code, and `matchData.json` + Glacier Series injection identically, verified directly against `PBLabs/src/net/test/vectors.json` and `match-vectors.json`.
Consequences: `pb-match` and `pb-client` interoperate drop-in with existing `pb-go` and `PBLabs` deployments.

## ADR-003: Browser WASM WebGL2 + Android APK Primary Client Targets
Status: accepted (2026-12-04)
Context: The user prioritized Browser WebAssembly and the existing `PBNeon-Android.apk` WebView shell (`AssetDiskCache` 1.5 GB + `PointerBridge.kt` `"pbmb-pointer"` `WebMessagePort`) over desktop-only packaging.
Decision: Target `wasm32-unknown-unknown` with Bevy `0.15` (`webgl2` feature, single-threaded compatible) and integrate directly with `"pbmb-pointer"` `MessagePort` for 120Hz gyroscope and OTG mouse input, while keeping native `x86_64-pc-windows-msvc` compiling cleanly for local development.
Consequences: Time queries use `web-time`, WebSockets use `ewebsock`, and `pb-proto-*` / `pb-ticket` avoid server-only crates in default features.

## ADR-004: Modern Clean "PB Neon" Tactical UI (`UI-RULES.md`)
Status: accepted (2026-12-04)
Context: The legacy `1024x768` Cross layout requires bitmap stretching and suffers from small text on mobile/widescreen displays.
Decision: Build the Bevy HUD and UI around `UI-RULES.md`: Bahasa Indonesia labels, body text >=14–16px, primary metrics ~28px bold, buttons >=44px tall, single calm cyan accent (`#06B6D4`) on dark slate (`#0B1120`), and semantic status badges paired with explicit text labels.
Consequences: Clean readability on both desktop browsers and mobile Android viewports.

## ADR-005: Wave 1 Dual-Track Scope
Status: accepted (2026-12-04)
Context: Both dedicated match server performance (zero-GC Rust relay) and client readiness need validation early.
Decision: Deliver Track A (`pb-ticket`, `pb-config`, `pb-proto-pb`, `pb-proto-matchudp`, `pb-match-core`, `pb-match-server`, `bins/pb-match` with full E2E parity tests) and Track B (`pb-client` playable tactical arena + optional `.glb` map loader + FPS controller + Touch HUD + Android `PointerBridge` + live 30Hz `pb-match` sync + `web-dist/`) in Wave 1.
Consequences: Both server and client can be tested live immediately at the end of Wave 1.

## ADR-006: Full Waves 2–5 Parity & Performance Architecture
Status: accepted (2026-12-05)
Context: Completing 100% parity with `pb-go`, `PBLabs`, and `gm-panel` as an isolated Pure Rust project without modifying the live Go deployment.
Decision:
1. **Standalone Isolation**: Bundle runtime config/data under `pb-rust/runtime/` and host GM panel under `pb-rust/web/gm/` and WASM client under `pb-rust/web-dist/`, served cleanly by `pb-web` alongside `/assets/*` (strict 404 on missing files).
2. **Lock-Free & Sharded Server Concurrency**: Shard rooms in `pb-match-core` (`DashMap<RoomKey, Arc<Mutex<Room>>>`), store static/shop catalogs in `ArcSwap` with pre-sliced `8000`-byte `bytes::Bytes` chunks, run WebRTC `ICEUDPMux` (`rel`/`unrel` DataChannels) on a 4 MB-buffered UDPv4 socket (`webrtc` 0.17 w/ `ring`), and offload post-match SQL persistence to a bounded async `DbWorker` outside room locks.
3. **Zero-Stutter Client Engine**: Separate world BVH triangle-mesh raycasts from split character capsule hitboxes, cache 1PV viewmodels in an `O(1)` pre-warmed visibility pool, partition `.glb` maps into `36m` spatial chunks, and provide reusable zero-alloc `pb-nav` A* pathfinding across both `pb-client` and `pb-bot-fleet`.
Consequences: Single-process `pb-server`, dedicated `pb-match`, single-binary `pb-bot-fleet`, and `web-dist/` WASM client achieve 100% protocol/feature parity with higher throughput and lower latency while leaving `pb-go` and `PBLabs` untouched.

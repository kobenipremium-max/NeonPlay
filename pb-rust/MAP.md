# PB Neon Pure Rust Port — Master Map

Workspace: `E:\Private Server\PB\pb-rust`
Reference repos (read-only): `E:\Private Server\PB\pb-go`, `E:\Private Server\PB\PBLabs`, `E:\Private Server\PB\gm-panel`
Standalone runtime data: `E:\Private Server\PB\pb-rust\runtime\{Config,Data}`

## Waves (100% Complete — 2026-12-05)

### Wave 1 — Done
- **Shared Core (WASM + Server):**
  - `crates/pb-ticket` — HMAC-SHA256 `SignalTicket` & `EnterTicket` (`ADR-002`)
  - `crates/pb-config` — `Settings.ini`, `ServerConfig.json`, `Events/Play.json`, `PB_*` env overrides, WebRTC UDP & static directory config
  - `crates/pb-proto-pb` — Little-endian packet `Reader`/`Writer`, `CMess` stream cipher, `FrameDecoder`, LCG session seeds, ConnectAck `2306`, optional `server` feature (`RSA-1360` + dual WS & `TCP_NODELAY` session loop + zero-copy `Bytes` queue)
  - `crates/pb-proto-matchudp` — `Bitwise` rotation, `Udp121` C2S/S2C cipher, IEEE-754 `Half`, `MatchHeader`, `ActionIn`/`ActionOut` codec
- **Dedicated Match Server:**
  - `crates/pb-match-core` — Room-sharded (`DashMap<RoomKey, Arc<Mutex<Room>>>`) state machine, `MatchData` + Glacier + Neon Series injection + `apply_authentic_pb_match_balance`, anti-cheat
  - `crates/pb-match-server` — Axum WS `/match` + `/health` + `/internal/{respawn,round,end,disconnect,kick,leader}` + `rtc.rs` WebRTC UDP DataChannel engine (`rel` ordered + `unrel` unordered `max_retransmits=0` on single 4MB-buffered `ICEUDPMux` UDP socket)
  - `bins/pb-match` — Standalone dedicated match server binary + optional AC webhook

### Wave 2 — Done
- `crates/pb-nav` — `wasm32` + native `navgraph.bin` parser, generation-counter zero-alloc A* solver, corridor crowd penalty, lateral teammate separation, tactical squad roles (`Flanker`, `Anchor`, `Rusher`), cover search, Bomb Mission AI (`BotBombDriver`)
- `bins/pb-bot-fleet` — Unified CLI (`provision <staging_dir>` + `run` single-process async 30Hz Rust AI bot fleet replacing 11 Node.js containers)

### Wave 3 — Done
- `crates/pb-db` — `deadpool-postgres` pool + `tokio-postgres-rustls` (`ring`), NFKC + `scrypt(16384,8,5,32)` + `$2*` bcrypt verification, `h:` stored tokens, schema ensure, accounts/devices/HWID bans/AC detections/HUD config
- `crates/pb-shared` — `ArcSwap` lock-free `DataStore` & `ShopStore` with pre-chunked `8000`-byte `Bytes` shop buffers, full DAO/models/items/rank/rewards/time/translation
- `crates/pb-auth` — Full Auth server (10 binary opcodes + `auth-bot` + `MetaHandler` JSON protocol verified against `meta-vectors.json`)
- `crates/pb-web` — Full Axum Gateway (`/health`, `/match`, `/tcp`, `/api/ping`, `/api/register`, `/api/login`, `/api/nodes`, `/api/ranking`, `/api/live-matches`, `/api/sim/stats`, `/api/reports`, `/api/private/*` incl. `hud-config`, `/api/gm/*`), plus strict-404 `/assets/*`, `/gm/*`, and `/` static serving
- `web/gm/` — Standalone GM Admin Panel (`UI-RULES.md` compliant)

### Wave 4 — Done
- `crates/pb-game` — All 148 Game opcodes, multi-server/channel manager, 16-slot Room state machine (DM, Bomb Mission, FFA, AI Practice, 1v1/PvP countdown, host failover), `InProcessMatchBridge` + async `RemoteMatchClient`, bounded write-behind `DbWorker`, all `1050` Battle Items & `1052` Coupons, Clan & Clan War, Profile/Missions/Titles/Beret, Friends/Notes/Whisper, Vote Kick, Chat Guard, Player & GM commands, Reports & Bug Reports
- `bins/pb-server` — Unified production server binary (`Auth + Game + Match + Web API + Static Web/GM/Assets + 2-strike HWID AC`)

### Wave 5 — Done
- `crates/pb-client` — Full Bevy `0.15` WebGL2 WASM (`web-dist/`) + Native client:
  - Complete `UI-RULES.md` Indonesian UI (Login/Register, Server/Channels, Lobby, Ready Room, Shop/VIP/Glacier/Neon, Inventory w/ `1050` badges & `1052` coupon modals + 2-layer Clan Mark Picker + PB Inspector, Clan/Clan War, Friends/Notes, Profile/Missions/Titles, Settings `Lite`/`Standar`/`HD` + Cache Manager + Interactive Mobile HUD Editor)
  - WebRTC DataChannel + WS match transport w/ 30Hz sender-clock jitter buffer + Android `"pbmb-pointer"` 120Hz bridge
  - Real `.glb` maps (`36m` spatial culling, `pbBrightness`), BVH KCC & wall penetration, split hitbox queries, `O(1)` pre-warmed 1PV viewmodel pool + `models_lod` 3PV, Dual `B`, Scope sway, Shotgun multi-pellet batching, Glacier & Neon shaders/orbital bursts/kill banners, `.ogg`/`.wav` 3D audio, and offline `pb-nav` tactical bots
- `web/` (`index.html`, `rtc-bridge.js`, `sw.js`, `manifest.json`) & `scripts/build-web.ps1` -> `web-dist/`

## Quick Launch Commands
- Unified server: `.\target\release\pb-server.exe` (set `PB_WEB_HOST`/`PB_WEB_PORT`, `DB_*`, `PB_TICKET_SECRET`, `PB_MATCH_UDP_ADDR`, `PB_ASSETS_DIR`)
- Dedicated match node: `.\target\release\pb-match.exe` (`PB_MATCH_ADDR`, `PB_MATCH_UDP_ADDR`, `PB_TICKET_SECRET`)
- Bot fleet: `.\target\release\pb-bot-fleet.exe run` (or `provision <staging_dir>`)
- Rebuild WebGL2 WASM: `powershell -ExecutionPolicy Bypass -File .\scripts\build-web.ps1`

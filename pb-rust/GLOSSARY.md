# PB Neon Rust Glossary

| Original Term (`pb-go` / `PBLabs`) | Meaning | Rust Name (`pb-rust`) |
|---|---|---|
| `CMessEncrypt` / `CMessDecrypt` | Auth/Game TCP & WS stream cipher with 4-byte header `[r0, r1, r2, padLen]` and `0x8000` length flag | `pb_proto_pb::cmess::{cmess_encrypt, cmess_decrypt}` |
| `NextSessionSeed` | LCG `(seed * 214013 + 2531011) >> 16 & 0x7fff` | `pb_proto_pb::cmess::next_session_seed` |
| `WriteConnectAck` (`2306`) | Initial server handshake containing RSA-1360 modulus/exponent and `sessionSeed` | `pb_proto_pb::cmess::write_connect_ack` |
| `BitwiseEncrypt` / `BitwiseDecrypt` | Circular bit-rotation across the entire UDP/match payload by `shift in 1..=7` | `pb_proto_matchudp::bitwise::{bitwise_encrypt, bitwise_decrypt}` |
| `Udp121Cipher` | Stateful 4-byte key1/key2 cipher; C2S uses step `+8`, S2C uses step `+14` | `pb_proto_matchudp::cipher::{udp121_encrypt_c2s, udp121_decrypt_c2s, udp121_encrypt_s2c, udp121_decrypt_s2c}` |
| `Half` / `Half3` | IEEE-754 binary16 float (`u16`) and 3D coordinate `(X, Y, Z)` | `pb_proto_matchudp::half::{to_half, from_half}`, `pb_match_core::types::Half3` |
| `MatchHeader` | 17-byte header on match datagrams (`Opcode`, `Slot`, `Time`, `Round`, `Length`, `Respawn`, `RoundNumber`, `AccountID`, `Unk1`, `Unk2`) | `pb_proto_matchudp::datagram::MatchHeader` |
| `RoomKey` | Pair `(unique_room_id: u32, room_seed: u32)` formatted as `"<hex>-<hex>"` | `pb_proto_matchudp::datagram::RoomKey`, `pb_match_server::room_key_string` |
| `SignalTicket` / `EnterTicket` | Base64url HMAC-SHA256 signed session tokens | `pb_ticket::{SignalTicket, mint_signal_ticket, read_signal_ticket, mint_enter_ticket, read_enter_ticket}` |
| `ActionIn` / `ActionOut` | Decoded / encoded per-entity action record inside PVP/PVE match frames | `pb_proto_matchudp::actions::{ActionIn, ActionOut}` |
| `RespawnSyncIn` | JSON payload on `/internal/respawn` syncing slot loadout, HP bonus, leader slot | `pb_match_core::types::RespawnSyncIn` |
| `GameSyncOut` | Dedicated match -> game server JSON event (`"sabotage"`, etc.) | `pb_match_core::types::GameSyncOut` |
| `PointerBridge` (`"pbmb-pointer"`) | Android WebView `WebMessagePort` channel for 120Hz gyro & OTG mouse deltas | `pb_client::android_bridge` |

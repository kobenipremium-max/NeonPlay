# PB Neon — Dedicated Gameplay Node (`pb-match`) di VPS

Split architecture ini memisahkan **gameplay real-time (`/match`)** ke VPS (`2 vCPU EPYC Genoa / 2 GB RAM`), sementara **Web/Assets/Auth/Lobby/Database/External Bots** tetap berjalan di server lokal (`10.0.0.10`).

## 1. Syarat DNS (Cloudflare)
- Buat A record: `match.example.com` → `203.0.113.10`
- **WAJIB Proxy OFF (Grey Cloud / DNS-Only)** supaya WebSocket gameplay langsung ke VPS (tidak muter lewat Cloudflare tunnel) dan Caddy bisa menerbitkan sertifikat TLS Let's Encrypt otomatis.
- Buka firewall port `80/tcp`, `443/tcp`, dan `443/udp` di VPS.

## 2. Build & Jalankan di VPS
1. Jalankan di PC lokal:
   ```powershell
   powershell -ExecutionPolicy Bypass -File "E:\Private Server\PB\ops\vps-match\build-pack.ps1"
   ```
2. Salin isi `ops\vps-match\dist\` ke `/opt/pb-match` di VPS.
3. Buat `/opt/pb-match/.env` dari `.env.example` dan samakan `PB_TICKET_SECRET` dengan `/opt/pblabs-dev/.env` di `10.0.0.10`.
4. Jalankan di VPS:
   ```bash
   cd /opt/pb-match && docker compose -f compose.vps.yml up -d --build
   ```
5. Cek health:
   ```bash
   curl -s https://match.example.com/health
   ```

## 3. Switch Trafik Gameplay dari `10.0.0.10` ke VPS
Tambahkan env berikut pada service `backend` di `/opt/pblabs-dev/compose.yml` (`10.0.0.10`) lalu re-create `backend` & rebuild image bot runner:
```yaml
PB_MATCH_PUBLIC_URL: "wss://match.example.com"
PB_MATCH_INTERNAL_URL: "https://match.example.com"
```
> Pastikan bot runner image di-rebuild dari `PBLabs/src/net/test/externalBots.live.ts` yang sudah membaca `ep.matchUrl` sehingga bot eksternal juga masuk ke room di VPS.

## 4. Rollback Cepat (1 Menit)
Hapus/kosongkan `PB_MATCH_PUBLIC_URL` dan `PB_MATCH_INTERNAL_URL` di `/opt/pblabs-dev/compose.yml`, lalu recreate `backend` di `10.0.0.10`. Gameplay langsung kembali ke `pb-server` lokal.

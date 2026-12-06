# PB Neon — Panduan Migrasi Full Core ke VPS (Opsi A + Origin Aset Lokal + CDN Cloudflare)

Arsitektur ini memindahkan seluruh **core production** (`pb-server`, `pb-match`, `PostgreSQL 17`, `Caddy`, `gm-panel`, `web-dist`) ke VPS (`2 vCPU / 2 GB RAM`), sementara:
- **Aset 5.1 GB (`/assets/*`)** tetap dilayani dari `10.0.0.10` lewat `https://assets.example.com` di belakang **Cloudflare CDN (Free Plan, tanpa debit card)** sehingga 90%+ download diserap cache edge Cloudflare.
- **11 container External AI Bot** tetap berjalan di server lokal `10.0.0.10` dan connect ke `wss://example.com` / `wss://match.example.com`.

> *(Opsional)* Jika suatu saat ingin memindahkan aset 5.1 GB ke Cloudflare R2, skrip [publish-r2.mjs](file:///e:/Private%20Server/PB/ops/vps-full/publish-r2.mjs) juga sudah mendukung upload langsung ke R2 (tanpa `--direct`).

---

## 1. Origin Aset `assets.example.com` di `10.0.0.10` (Sudah Aktif)

Di `10.0.0.10` sudah disiapkan:
- `/opt/pblabs-dev/asset-map.json` (dibuat dengan `node /opt/pblabs-dev/publish-r2.mjs --src /opt/pblabs-dev/PBLabs/public/assets --out /opt/pblabs-dev/asset-map.json --direct`).
- Nginx origin lokal `127.0.0.1:18230` (`/etc/nginx/sites-available/assets.example.com`) dengan header CORS `*` dan `CDN-Cache-Control: public, max-age=2592000`.
- Ingress `cloudflared` (`/etc/cloudflared/pblabs.yml`) untuk `assets.example.com -> http://127.0.0.1:18230`.

Yang perlu ditambahkan di **Cloudflare Dashboard (`example.com`)**:
1. **DNS:** Tambah CNAME `assets` → `52c68c21-04d0-4c06-8341-cff2479037b9.cfargotunnel.com` dengan **Proxy ON (Orange Cloud)**.
2. **Caching → Cache Rules:** Buat rule untuk `Hostname equals assets.example.com` (dan `URI Path starts with /assets/`):
   - **Cache eligibility:** Eligible for cache
   - **Edge TTL:** Ignore cache-control / Override 1 bulan (biar `.glb`, `.ogg`, `.dds`, `.json` ter-cache maksimal di edge Cloudflare, kecuali `/asset-map.json` yang cukup 60 detik / Bypass).

---

## 2. Build Pack VPS & Frontend `dist/` (dengan `VITE_ASSET_BASE`)

1. Di PC lokal, bangun binary Go static (`pb-server` & `pb-match`) dan pack VPS:
   ```powershell
   powershell -ExecutionPolicy Bypass -File "E:\Private Server\PB\ops\vps-full\build-pack.ps1"
   ```
2. Di `10.0.0.10`, build production frontend dengan `VITE_ASSET_BASE` mengarah ke `assets.example.com`:
   ```bash
   docker run --rm \
     -v /opt/pblabs-dev/PBLabs:/app \
     -v /opt/pblabs-dev/asset-map.json:/tmp/asset-map.json:ro \
     -v pblabs-lan_frontend-modules:/app/node_modules \
     -v pblabs-lan_backend-modules:/app/server/node_modules \
     -w /app \
     -e VITE_API_URL=https://example.com \
     -e VITE_GW_URL=wss://example.com \
     -e VITE_ASSET_BASE=https://assets.example.com \
     -e PB_ASSET_MAP_FILE=/tmp/asset-map.json \
     node:24.13.0-bookworm-slim npm run build:prod
   ```
3. Salin hasil build `/opt/pblabs-dev/PBLabs/dist/*` (plus `/opt/pblabs-dev/downloads/*`) ke folder `web-dist/` dan `downloads/` di dalam `/opt/pb-vps/` di VPS.

---

## 3. Dump & Restore Database PostgreSQL (`10.0.0.10` → VPS)

1. Dump database live dari `10.0.0.10`:
   ```bash
   docker exec pblabs-lan-db-1 pg_dump -U postgres -d pb -Fc -f /tmp/pb.dump
   docker cp pblabs-lan-db-1:/tmp/pb.dump /opt/pblabs-dev/pb.dump
   ```
2. Salin isi `ops/vps-full/dist/` + `pb.dump` ke `/opt/pb-vps/` di VPS `203.0.113.10`.
3. Buat `/opt/pb-vps/.env` dari `.env.example` dan isi `PB_DB_PASS` serta `PB_TICKET_SECRET`.
4. Nyalakan database dulu di VPS lalu restore dump:
   ```bash
   cd /opt/pb-vps
   docker compose -f compose.vps-full.yml up -d db
   # tunggu status healthy, lalu restore:
   docker cp pb.dump pb-db:/tmp/pb.dump
   docker exec pb-db pg_restore -U postgres -d pb --clean --if-exists /tmp/pb.dump
   ```
5. Nyalakan seluruh stack VPS:
   ```bash
   docker compose -f compose.vps-full.yml up -d --build
   ```

---

## 4. Cutover DNS & Arahkan Bot Lokal (`10.0.0.10`)

1. Di **Cloudflare DNS** untuk `example.com`:
   - `example.com` → A record `203.0.113.10` (Proxy ON / Orange Cloud, atau Grey Cloud).
   - `match.example.com` → A record `203.0.113.10` (**WAJIB Proxy OFF / Grey Cloud**).
   - `assets.example.com` → CNAME `52c68c21-04d0-4c06-8341-cff2479037b9.cfargotunnel.com` (**Proxy ON / Orange Cloud**).
2. Pastikan firewall VPS membuka `80/tcp`, `443/tcp`, `443/udp`, dan `8443/udp` (jalur UDP WebRTC DataChannel `pb-match` yang langsung mem-bypass Caddy).
   *(Opsional untuk jitter minimal)*: terapkan profil kernel `99-pb-fps-sysctl.conf`:
   ```bash
   sudo cp 99-pb-fps-sysctl.conf /etc/sysctl.d/99-pb-fps.conf && sudo sysctl --system
   ```
3. Update target URL pada 11 container bot di `10.0.0.10` agar login & connect ke `https://example.com` / `wss://match.example.com` (bukan `10.0.0.10:8090` lokal).
4. Verifikasi live:
   - `curl -I https://example.com/` → `200 OK`
   - `curl -s https://example.com/api/ping` → `200 OK`
   - `curl -s https://match.example.com/health` → `200 OK`
   - `curl -s https://assets.example.com/asset-map.json | head -c 120` → JSON `{"v":1,"dirs":...}`

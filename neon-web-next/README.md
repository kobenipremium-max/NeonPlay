# Neon Web Next

Neon Web Next adalah repo kerja untuk menyusun dan menguji peningkatan terhadap PBLabs aktif. Setiap perubahan berangkat dari sumber yang benar-benar dipakai build berjalan. PBLabs tetap menyediakan klien produksi, dan pb-go tetap menyediakan backend. upstream-webport dipakai untuk membandingkan struktur, implementasi, dan dokumentasi.

## Baseline produksi

- **Frontend:** checkout PBLabs di `../PBLabs`, branch `main`, commit dasar `4b26183` plus perubahan lokal. Ref Git dasarnya belum mencakup 105 file yang diubah dan 22 file baru pada saat diperiksa.
- **Backend:** `../pb-go` dan konfigurasi deployment aktif adalah acuan kontrak login, room, match dedicated, akun dan progres.
- **Pembanding:** `../upstream-webport`, branch `main`, commit `10b898c`. Remote Git lokal `pblabs` dan `upstream` memudahkan pengecekan ref. Isi working tree PBLabs perlu diperiksa langsung jika fiturnya belum tercatat di ref Git.
- **Verifikasi 1 Desember 2026:** portal live menyajikan `index-BpsYUAUo.js` dan API ping merespons. Hash sumber lokal dan server cocok untuk `accountScreen.ts`, `changelog.ts`, `showroom.ts`, `battle.ts`, dan `vite.config.ts`. Lima file ini merupakan sampel, jadi kandidat berikutnya perlu dicocokkan dengan server sebelum diedit.

## Cara membawa perubahan

1. Mulai dari file PBLabs aktif yang ingin diperbaiki. Cocokkan versinya dengan sumber rilis sebelum menyiapkan perubahan terisolasi.
2. Bandingkan jalur yang sama di upstream. Catat perilaku yang bisa diuji dan cek apakah sudah ada di PBLabs, termasuk di file lain. Ambil bagian yang diperlukan sebagai perubahan kecil yang bisa direview.
3. Jalankan typecheck, build dan tes sesuai area. Untuk login dan match, gunakan staging dengan akun uji dan `pb-go` yang kompatibel. Cocokkan alur sebelum dan sesudah perubahan.
4. Rilis frontend sebagai aset statis setelah preview terverifikasi. Simpan halaman masuk dan bundle ber-hash sebelumnya agar tab yang sudah terbuka bisa tetap memuat chunk lamanya dan rilis bisa dikembalikan. Perubahan portal dan lobby yang hanya menyentuh frontend mengikuti jalur ini tanpa restart backend atau bot dan tanpa perubahan data.
5. Rilis backend atau skema hanya untuk fitur yang membutuhkannya, melalui proses tersendiri. Jika container backend diganti, cek kembali koneksi bot karena container bot sebelumnya terikat ke namespace jaringan backend.

## Kandidat dari upstream

| Temuan | Status di PBLabs | Tindakan |
| --- | --- | --- |
| Fallback animasi showroom dari commit `56592c2` | `src/game/charAnimLib.ts` identik di kedua checkout dan sudah memakai `UI_IdleA` jika `UI_Idle_Stand` tidak punya clip. | Gunakan sebagai pemeriksaan regresi showroom. |
| Respons 404 untuk aset yang hilang dan kesiapan PostgreSQL di mode dev dari `2b1dcad` | PBLabs sudah memiliki `missingAssets404()` serta pengecekan `pg_isready`. | Pertahankan perilaku dan uji di lingkungan dev. |
| Dokumentasi arsitektur dan pemisahan tanggung jawab | Upstream punya peta alur client, state, room dan match. Portal aktif menyatukan rendering, autentikasi, polling, ranking dan modal. | Rapikan portal aktif per tanggung jawab dan dokumentasikan alur dedicated yang dipakai sekarang. |

## Apa yang berbeda

| Area | upstream-webport | PBLabs dan pb-go |
| --- | --- | --- |
| Portal | `src/ui/accountScreen.ts` berisi 133 baris. Alur masuk lebih kecil. | File yang sama mencapai 695 baris dan mencakup tampilan portal, autentikasi, polling room, ranking, laporan, changelog, serta link unduhan. |
| Lobby | `src/lobby/screensCross/app.ts` sudah mencapai 1.773 baris. Folder `docs/` menjelaskan pembagian client, server, dan P2P. | File yang sama 1.876 baris. Hub tambahan di `privatePanel.ts` berisi 862 baris. |
| Match online | README dan `src/host/` mendokumentasikan leader sebagai host WebRTC. Server TypeScript menangani room dan progres. | Klien menyediakan jalur dedicated di `src/p2p/dedicated.ts`. pb-go menyediakan gateway, room, match, dan penyimpanan progres. Jalur dedicated masuk cakupan uji kompatibilitas. |
| Fitur layanan | Struktur dasar login, lobby, room, dan match sudah ada. | Portal terhubung ke ranking dan daftar match live. Checkout juga punya editor HUD HP, alur unduhan APK, hub dan fitur Shop. |

Perbandingan mencakup file Git yang terlacak dan file baru yang belum dilacak di `src/` serta `server/src/`. Upstream `10b898c` memiliki 412 file dalam cakupan ini. Di checkout PBLabs berbasis `4b26183`, 275 file identik, 137 berubah, dan 24 bertambah. Angka ini mengukur perubahan struktur dan isi file. Kualitas visual perlu dibandingkan langsung di browser.

## Urutan implementasi

| Prioritas | Bagian | Selesai saat |
| --- | --- | --- |
| 1 | Portal dan daftar room | Satu layar mengutamakan room aktif, tombol masuk akun dan unduhan Android. Changelog dan ranking dibuka saat diperlukan. Tampilan terbaca di desktop dan HP. Refaktor portal aktif dengan mempertahankan kontrak login dan endpoint yang sudah berjalan. Data contoh dapat dipakai untuk preview. |
| 2 | Login, lobby, dan room | Klien membaca data dari lingkungan uji. Dua akun bisa login, membuat atau bergabung ke room, memilih tim dan menekan Ready. Verifikasi kompatibilitas alur room dan status yang terlihat di portal serta lobby. |
| 3 | Match dedicated | Dua klien menyelesaikan satu siklus Ready → Start → skor akhir → kembali ke lobby. Uji putus-sambung dan klien keluar mencakup perpindahan state. Gunakan alur dedicated aktif sebagai baseline. Evaluasi WebRTC jika ada kebutuhan fallback yang teruji. |
| 4 | Kontrol mobile | Tembak Kiri, layout HUD layar penuh, gyroscope, dan penyimpanan konfigurasi lolos uji di Android. Mode ringan diuji dengan perangkat dan skenario yang sama pada build pembanding. |
| 5 | Shop, inventory, hadiah, dan Title Major | Harga di layar cocok dengan backend. Pembelian, pemberian hadiah, klik ulang saat retry, dan pemberian baret diuji dengan akun khusus di staging. |

Struktur awal yang dituju adalah modul portal, lobby, match, dan mobile. Modul portal memiliki rendering dan tindakan pengguna. Modul jaringan memiliki permintaan, parsing respons dan koneksi. Jika lapisan tampilan perlu data contoh, data itu masuk melalui interface yang sama dengan sumber staging. Untuk grafis dan konten permainan di proyek baru, gunakan aset orisinal atau aset dengan izin yang sesuai. README upstream menyatakan lisensi MIT berlaku untuk kode proyek dan mengecualikan konten Point Blank.

## Pemeriksaan awal

- `npm run typecheck` di PBLabs lulus.
- `go test ./...` di pb-go lulus.
- Menjalankan dua file tes match yang sama pada kedua checkout menghasilkan 18 lulus dan 3 gagal dari 21 tes. Kegagalan yang sama terkait inisialisasi data anti-cheat, batas damage, dan satu entri statistik item. Hasil ini menjadi baseline sebelum mengubah alur match.
- Repo kerja ini belum berisi perubahan frontend. Milestone pertama adalah merapikan portal dan daftar room dari sumber PBLabs aktif, lalu menguji hasilnya di preview.

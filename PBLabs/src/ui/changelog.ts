export const APP_VERSION = "2.13.2";
export const APP_VERSION_LABEL = `v${APP_VERSION}`;

export interface ChangelogItem {
  tag: "BARU" | "FIX" | "UPGRADE";
  text: string;
}

export interface ChangelogEntry {
  version: string;
  date: string;
  title: string;
  summary: string;
  items: ChangelogItem[];
}

export const CHANGELOG_ENTRIES: ChangelogEntry[] = [
  {
    version: APP_VERSION_LABEL,
    date: "5 Desember 2026",
    title: "Mobile FPS Boost, Early-Z GPU Optimizer & Android Game Mode APK v2.7.1",
    summary: "Mengembalikan Hardware Early-Z di seluruh shader GPU mobile, memindahkan Kecerahan ke shader WebGL agar bebas drop ke 30 FPS, memperkecil sel frustum culling map mobile ke 36m, meringankan shader Glacier & raycast trimesh, serta merilis APK v2.7.1 Mode Game resmi dengan proteksi cache 1.5 GB.",
    items: [
      { tag: "FIX", text: "<strong>Aktifkan Hardware Early-Z GPU Mobile &amp; Kecerahan via Shader</strong> — Memperbaiki shader map, karakter, dan senjata agar tidak mengeksekusi <code>discard</code> pada permukaan solid serta memindahkan pengaturan Kecerahan dari filter CSS ke uniform shader WebGL langsung (bebas penurunan ke 30 FPS saat ubah kecerahan)." },
      { tag: "UPGRADE", text: "<strong>Optimasi Frustum Culling Map (36m), Glacier Mobile Shader &amp; Anti-Stutter Respawn 8v8</strong> — Memecah batch map mobile menjadi sel <code>36m</code> agar geometri belakang kamera ter-cull, meringankan shader senjata Glacier di HP, menghapus rebuild material saat spawn-protection 8v8, mengurangi raycast trimesh per frame, serta mempercepat respons Dynamic Resolution sebelum terkunci VSync 30 FPS." },
      { tag: "UPGRADE", text: "<strong>Android APK v2.7.1 Resmi Mode Game (90Hz/120Hz) &amp; Proteksi Cache 1.5 GB</strong> — Menambahkan flag <code>appCategory=\"game\"</code> agar Game Turbo / Game Space / GOS mengenali NEON PLAY sebagai game penuh tanpa limit 30/60Hz, serta menjaga cache aset <code>1.5 GB</code> tetap utuh saat update APK." },
    ],
  },
  {
    version: "v2.13.1",
    date: "4 Desember 2026",
    title: "Kill Feed Klasik Bersih, Parity Penuh Clan Classic UI, Match UDP & Paket Aset Terbaru v2.13.1",
    summary: "Mengembalikan Kill Feed pojok kanan atas ke tampilan 1 baris klasik Point Blank tanpa kotak menutupi tombol HP/aim, menuntaskan seluruh fitur Clan di Classic UI agar setara dengan Neon UI, mengaktifkan jalur UDP WebRTC (:8443) untuk match, dan memperbarui seluruh 6 paket unduhan aset server.",
    items: [
      { tag: "FIX", text: "<strong>Kill Feed Kembali Klasik &amp; Bebas Halangi Layar</strong> — Menghapus kartu kotak besar pojok kanan atas dan mengembalikan Kill Feed 1 baris transparan autentik Point Blank (posisinya rapi di bawah slot senjata pada layar Mobile)." },
      { tag: "UPGRADE", text: "<strong>Parity Penuh Clan di Classic UI &amp; Bahasa Indonesia</strong> — Mengaktifkan panel <em>Pengaturan Lain</em> (Hak Akses Staff, Syarat Pangkat/Status Rekrutmen, Pesan Kotak Surat Massal, Ganti Nama &amp; Emblem Clan), dialog <em>Undang Pemain</em>, detail lengkap pendaftar clan, scroll daftar member/pendaftar, serta terjemahan Bahasa Indonesia penuh." },
      { tag: "UPGRADE", text: "<strong>Match WebRTC UDP (:8443) &amp; Sinkronisasi 6 Paket Aset v2</strong> — Menambahkan jalur DataChannel UDP latensi rendah (dengan fallback WebSocket otomatis) dan membangun ulang seluruh 6 paket aset modular terbaru (<code>core</code>, <code>maps-popular</code>, <code>ui-full</code>, <code>chars-equip</code>, <code>maps-extra</code>, <code>weapons-models</code>)." },
    ],
  },
  {
    version: "v2.13.0",
    date: "4 Desember 2026",
    title: "All-Weapons End-to-End Parity, Redesign UI Ganti Senjata & Mobile HUD Taktis v2.13.0",
    summary: "Memastikan seluruh senjata milik pemain (bukan hanya Glacier) tampil & berfungsi penuh dari Inventori hingga Respawn, merombak UI Ganti Senjata/Respawn agar semua senjata terlihat jelas, menggabungkan tombol Dual + Laser menjadi satu tombol multifungsi (2x), serta menghadirkan Mobile HUD bersih ala masukan pemain dengan Edit HUD 4-tab.",
    items: [
      { tag: "UPGRADE", text: "<strong>Parity Penuh Seluruh Senjata Milik Pemain &amp; Anti-Cheat Server</strong> — Semua senjata yang dimiliki pemain di Inventori kini muncul utuh saat Respawn (<code>T</code>), lengkap dengan fallback statistik &amp; efek tembak/scope/model 3D untuk senjata pasca-2017 (<em>Kar98k TSR</em>, <em>Cheytac SoS</em>, <em>L115A1 Dolphin</em>, <em>Bone Knife</em>, dll.), serta perbaikan Scope Pindad SS3." },
      { tag: "UPGRADE", text: "<strong>Redesign UI Respawn &amp; Ganti Senjata (PC &amp; Mobile)</strong> — Mengganti panel karosel sempit menjadi antarmuka Taktis HD dengan tab 5 slot, filter kelas senjata, kolom pencarian cepat, serta grid kartu bergambar yang menampilkan seluruh senjata sekaligus tanpa harus mengklik panah satu per satu." },
      { tag: "UPGRADE", text: "<strong>Gabung Tombol Dual + Laser (Multifungsi 2×) &amp; HUD Taktis Ringkas</strong> — Tombol <em>Dual</em> dan <em>Laser</em> kini menyatu menjadi satu tombol pintar di HUD Mobile (menyalakan Laser atau beralih Single ↔ Dual secara otomatis, dan mendukung tap ganda pada senjata yang memiliki keduanya). Tampilan default kini memakai ikon bulat ring emas bersih yang tidak memenuhi layar." },
      { tag: "BARU", text: "<strong>Edit HUD 4-Tab, Analog Jalan Pelan &amp; Sembunyikan Tombol</strong> — Menghadirkan menu <code>Edit HUD</code> ringkas (<em>Gaya</em>, <em>Tembakan</em>, <em>Tombol</em>, <em>Sensitivitas / Giroskop</em>) lengkap dengan opsi <em>Sembunyikan</em> per tombol, <em>Joystick Tetap / Mengambang</em>, zona analog <em>Jalan pelan sampai</em> (ditandai cincin kuning), <em>Lari otomatis</em>, serta <em>Berdiri saat bergerak setelah jongkok</em>." },
    ],
  },
  {
    version: "v2.12.0",
    date: "4 Desember 2026",
    title: "Classic Polish & EXP Bar, Redesign Kill Broadcast Tengah, & Full Parity Senjata/Karakter v2.12.0",
    summary: "Menutup kotak kosong di jendela Komunitas Classic dan melokalkannya ke Bahasa Indonesia, menampilkan progress bar EXP bar bawah secara tajam untuk semua pangkat, merombak Kill Broadcast tengah layar (Glacier & Standar HD) agar tampil garang ala Point Blank asli, serta menuntaskan port ID, ikon, Dual Mode, dan efek tembak/scope seluruh senjata & karakter.",
    items: [
      { tag: "FIX", text: "<strong>Hapus Jendela Polos Komunitas &amp; Lokalisasi Indonesia</strong> — Menutup panel kosong semi-transparan pada jendela <em>Komunitas</em> Classic, menerjemahkan seluruh tab &amp; tombol (<code>Daftar Teman</code>, <code>Kotak Pesan</code>, <code>Tambah</code>, <code>Cari</code>, <code>Tutup</code>), serta memperkaya tekstur metalik bar bawah." },
      { tag: "FIX", text: "<strong>Progress Bar EXP Bar Bawah Selalu Terlihat</strong> — Memperbaiki bar EXP pada pelat bawah agar selalu tampil jelas lengkap dengan label <code>EXP</code>, isian neon cyan-biru, dan badge persentase / <code>MAX</code> termasuk untuk pangkat tinggi seperti Hero &amp; GM." },
      { tag: "UPGRADE", text: "<strong>Redesign Center Kill Broadcast (Glacier &amp; Standar HD)</strong> — Merombak total emblem Kill Broadcast tengah layar (<em>HEADSHOT</em>, <em>DOUBLE KILL</em>, <em>TRIPLE KILL</em>, <em>ULTRA KILL</em>) dengan render HD berlapis salju kristal, flare biru es, dan tipografi 3D metalik ala poster resmi Glacier Series, serta mempertajam 2× spanduk kill Point Blank standar." },
      { tag: "UPGRADE", text: "<strong>Port Penuh Senjata, Karakter, Ikon &amp; Efek In-Game</strong> — Memperbaiki ID <em>Kriss Vector SV</em> (<code>104054</code> Dual Mode aktif) dan <em>BoneKnife GRS</em> (<code>315005</code> DualKnife), memunculkan kembali <em>FAMAS G2 Scope</em> (<code>103051</code>), menambahkan karakter lengkap ke VIP Shop, menampilkan ikon identik di Toko, Inventori, VIP Shop, HUD kanan bawah &amp; Kill Feed, serta menyalakan penuh efek muzzle flash biru es Glacier, tracer, smoke, dan scope/dot-sight seluruh senjata." },
    ],
  },
  {
    version: "v2.11.0",
    date: "4 Desember 2026",
    title: "Classic Silver Bar, Clan Overhaul, Fair Bot HS & Fresh Glacier Kill Message v2.11.0",
    summary: "Mengembalikan bar bawah Classic bernuansa silver metalik ber-kontras tajam, melengkapi halaman Clan Classic (Clan Saya, Sorotan Terbaik, Member lengkap dengan Jabatan/Pangkat/Status Online, Chat Clan langsung, dan Riwayat), menurunkan rate headshot bot ke level adil, serta menghadirkan kartu Kill Message baru bergaya Glacier & Taktis.",
    items: [
      { tag: "UPGRADE", text: "<strong>Bar Bawah Classic Metalik Cerah</strong> — Memulihkan tampilan pelat silver-platinum autentik PB pada bar EXP, Gold, dan Cash dengan pemisah etsa tajam dan teks gelap kontras tinggi agar mudah dibaca di segala layar." },
      { tag: "UPGRADE", text: "<strong>Halaman Clan Classic Lengkap</strong> — Panel kiri <em>Clan Saya</em> kini menampilkan ikon Leader &amp; Level Clan, jumlah Staff, progress bar EXP Clan, tanggal dibuat, serta kotak <em>Chat Clan</em> aktif secara real-time; panel kanan menampilkan judul dinamis nama clan, tabel 5 kategori <em>Sorotan</em> (EXP, Kills, Menang, K/D, Match), daftar <em>Member</em> beserta Jabatan, ikon Pangkat &amp; status Online hijau, serta sub-tab <em>Riwayat</em>." },
      { tag: "UPGRADE", text: "<strong>Fresh Kill Message Cards (Glacier &amp; Standar)</strong> — Mengintegrasikan kartu Kill Feed baru hingga 3 kill terbaru di kanan atas: efek es bercahaya biru es + lencana <code>GLACIER</code> khusus kill dengan seri senjata Glacier, serta kartu taktis tegas &amp; bersih untuk kill reguler." },
      { tag: "FIX", text: "<strong>Penyesuaian Headshot Bot Lebih Adil</strong> — Menurunkan persentase bidik kepala bot dan memperhalus sebaran burst senapan bot agar duel melawan bot tetap seru, taktis, dan realistis tanpa sering terkena instant-headshot." },
    ],
  },
  {
    version: "v2.10.0",
    date: "4 Desember 2026",
    title: "3-Channel Architecture, Fix Karakter Wraith & Perbaikan Menyeluruh UI Classic v2.10.0",
    summary: "Menyederhanakan daftar channel menjadi 3 channel aktif berpenghuni penuh (PC, Mobile, Cross-Play), membereskan mesh tulang kering karakter Wraith/Grim Reaper yang sempat tembus/terpotong di showroom 3D, serta menutup seluruh celah bolong, tombol kosong, teks hitam tak terbaca, dan tabrakan header di UI Classic.",
    items: [
      { tag: "UPGRADE", text: "<strong>3 Channel Fokus: PC, Mobile &amp; Cross-Play</strong> — Seluruh tampilan Classic, Neon Desktop, dan Neon Mobile kini menampilkan tepat 3 channel yang terhubung langsung ke server bot aktif &amp; simulasi lobby (<code>01. PC — Desktop</code>, <code>02. Mobile — HP / Android</code>, dan <code>03. Cross-Play — Semua Perangkat</code>), dengan bingkai jendela channel yang dirapatkan rapi tanpa 12 baris kosong di bawahnya." },
      { tag: "FIX", text: "<strong>Fix Kaki / Tulang Kering Karakter Wraith &amp; Alpha Showroom 3D</strong> — Menurunkan ambang <code>alphaTest</code> material karakter menjadi <code>&le; 0.06</code> dengan rendering <code>DoubleSide</code> serta mengunci alpha kanvas buram non-transparan di shader 3D agar bagian bawah jubah dan tulang kering <code>Wraith</code> tidak lagi terpotong melayang." },
      { tag: "FIX", text: "<strong>Fix Semua Teks Tidak Tampil &amp; Area UI Bolong</strong> — Mencerahkan teks hitam-di-atas-gelap pada bar bawah (<code>Nickname</code>, <code>Total EXP</code>, <code>Gold</code>, <code>Cash</code>) dan caption redup, mengisi label Bahasa Indonesia pada seluruh tombol <code>Keluar</code> yang sempat kosong (Toko, Inventori, Klan, Detail Senjata), otomatis memilih room pertama agar panel kiri <em>Info Pertandingan</em> selalu terisi utuh tanpa celah 400px, melebarkan kotak input chat agar menutup lubang sebelah kiri, serta membatasi teks berjalan atas agar tidak menabrak kapsul <code>PING / FPS</code>." },
    ],
  },
  {
    version: "v2.9.0",
    date: "4 Desember 2026",
    title: "Combat Balance, Pro/Expert Bot AI & Classic UI Chrome v2.9.0 — Penyeimbangan Damage Autentik PB, Bot Pro Tajam, & UI Classic Tanpa Kotak Burik",
    summary: "Pembaruan besar keseimbangan pertempuran dan tampilan! Damage seluruh kelas senjata diselaraskan agar setara rasa Point Blank asli (klien + anti-cheat server sinkron 100%), kecerdasan bidik bot ditingkatkan ke level Pro/Expert, serta kotak-kotak bitmap buram di UI Classic dirombak dengan frame steel-navy HD yang bersih.",
    items: [
      { tag: "UPGRADE", text: "<strong>Penyeimbangan Damage Senjata Autentik Point Blank</strong> — Membereskan ketimpangan damage (memperbaiki <code>Pindad SS3 Silence</code> dari 2-tap <code>51</code> ke <code>34</code>, mengangkat <code>AUG A3</code> ke <code>29–30</code>, <code>SC-2010</code> <code>31</code>, <code>AK-47</code> <code>35</code>, <code>P90</code> <code>25–26</code>, Dual SMG <code>19–20</code>, <code>Cheytac/Tactilite/Kar98k</code> <code>102</code> agar 1-shot dada konsisten di 100–120 HP, <code>M1887</code> <code>25–26&times;9</code> peluru, serta menyelaraskan batas validasi <code>pb-match</code> anti-cheat)." },
      { tag: "UPGRADE", text: "<strong>Bot Pro/Expert Kini Benar-Benar Tajam &amp; Kompetitif</strong> — Menghapus paksaan sebaran peluru minimal <code>2.6&deg;</code> dan penurunan headshot <code>20%</code> pada bot publik, menambahkan prediksi gerak target (<em>velocity target leading</em>), memperbaiki bug bidik kepala jarak dekat, tembakan penuh 9 peluru <em>buckshot</em> untuk bot <code>M1887</code>, serta reaksi dan transisi tembak yang jauh lebih sigap." },
      { tag: "UPGRADE", text: "<strong>Perombakan Kotak UI Classic &amp; Tata Letak Bersih</strong> — Mengganti tekstur kotak bitmap 9-slice 2008 pada jendela Lobby, Ready Room, Daftar Server, Pop-up, Slot Tim Merah/Biru, Menu Bawah, dan tombol teks dengan panel vektor steel-navy HD yang rapi, memperbaiki teks kolom terpotong (<code>Deathmatch</code>, <code>Menunggu</code>, <code>Riwayat Musim</code>), dan memindahkan indikator <code>PING/FPS</code> ke jalur header atas agar tidak menumpuk judul." },
    ],
  },
  {
    version: "v2.8.0",
    date: "4 Desember 2026",
    title: "Combat Reflexes, Classic UI HD Remaster & Clan Overhaul v2.8.0 — Bot Pintar Menghindar, UI Klasik Lebih Tajam HD, Sistem Clan Lengkap & EXP Tetap x25",
    summary: "Peningkatan besar di gameplay dan UI! Bot kini langsung bereaksi menghindar (bunny-hop, zig-zag sprint, cari cover) saat tertembak dan tidak lagi meninggalkan room saat player loading map, UI Classic tampil jauh lebih tajam HD tanpa blur scaling, sistem Clan di UI Neon/Mobile/Classic & server dibereskan tuntas, serta rate EXP dikunci rapi di x25.",
    items: [
      { tag: "UPGRADE", text: "<strong>Refleks Bot Anti-Pasrah &amp; Stabilitas Room Bot</strong> — Memperbaiki bug di mana bot yang tertembak dari samping/belakang hanya berjalan lurus (<code>investigate</code>); bot kini langsung melakukan zig-zag sprint lateral, lompat hindar (bunny-hop + air-strafe), cari <em>cover</em> pemutus garis pandang tanpa jongkok melambat saat reload, whip-turn ke arah penembak, dan memperpanjang batas tunggu <code>STARTBATTLE</code> bot server menjadi <code>65 detik</code> agar bot tidak keluar massal saat host manusia sedang download map." },
      { tag: "UPGRADE", text: "<strong>Classic UI HD Remaster (Tetap Klasik, Jauh Lebih Tajam)</strong> — Menghapus lapisan CSS filter kontainer yang memaksa Chromium merasterisasi UI <code>1024&times;768</code> menjadi bitmap buram sebelum diperbesar, mengganti ikon senjata, karakter, topeng, baret, dan item pada Toko/Inventori/Room menjadi render <code>&lt;canvas&gt;</code> DPR tinggi dari atlas <code>2x</code> yang dipertajam, serta meningkatkan resolusi preview karakter 3D desktop sambil mempertahankan desain autentik Point Blank Classic." },
      { tag: "FIX", text: "<strong>Perombakan Total Sistem &amp; UI Klan (Neon PC, Mobile &amp; Classic)</strong> — Memperbaiki kursor input pencarian klan yang hilang fokus tiap ketik, menangani status pendaftar menunggu (<code>clanId &gt; 0 &amp;&amp; access === 0</code>) dengan tombol <em>Batalkan Pendaftaran</em>, menambahkan pemilih Emblem Klan 2-lapis lengkap (latar + ikon + warna + cek ketersediaan) saat Buat Klan &amp; Ganti Emblem, melengkapi aksi kelola anggota (<em>Angkat Staff</em>, <em>Turunkan</em>, <em>Jadikan Ketua</em>, <em>Keluarkan</em>, <em>Pesan Massal</em>, <em>Syarat Rank</em>, <em>Undang Pemain</em>, &amp; <em>Bubarkan Klan</em>), serta progres EXP Klan dari match reguler." },
      { tag: "FIX", text: "<strong>Rate EXP Match Dikunci Rapi di <code>x25</code></strong> — Menstandarkan perhitungan hadiah EXP seluruh mode permainan tepat di <code>x25</code> (<code>MatchExpMultiplier = 25</code>) tanpa penumpukan berlebih dari status CafePC/boost." },
    ],
  },
  {
    version: "v2.7.0",
    date: "4 Desember 2026",
    title: "Stabilitas Total v2.7.0 — Fix Manajer Aset & Cache, Perbaikan NavGraph 16 Map, AI Squad Taktis & Anti-Spike Ping 200ms+",
    summary: "Membereskan loop macet menu Manajer Aset & Cache di APK maupun web, memperbaiki 16 file navgraph.bin map yang korup (termasuk M. Station, Metro & Storm Tube), merombak total AI bot agar bermain taktis bersebar tidak berjalan serombongan, dan menstabilkan ping lobby agar tidak melonjak 200+ ms selesai match.",
    items: [
      { tag: "FIX", text: "<strong>Fix Menu Manajer Aset &amp; Cache (APK Native &amp; Browser)</strong> — Memperbaiki bug loop <code>\"Versi cache baru sudah siap. Klik Muat Ulang Halaman...\"</code> yang membuat tombol <em>Download Semua</em> terkunci permanen di aplikasi Android (karena APK memakai cache disk native <code>AssetDiskCache 1.5 GB</code> tanpa Service Worker), serta mengaktifkan registrasi/aktivasi otomatis Service Worker dan dukungan CacheStorage langsung di browser." },
      { tag: "FIX", text: "<strong>Perbaikan Total 16 NavGraph Map + Optimasi Map Raksasa</strong> — Memulihkan <code>navgraph.bin</code> pada 16 map yang sempat kosong (<code>M. Station</code>, <code>Metro</code>, <code>Port Acaba</code>, <code>Storm Tube</code>, <code>Supply Base</code>, <code>Two Towers</code>, <code>Machu Picchu</code>, <code>Dinolab</code>, <code>Pumpkin Hollow</code>, <code>Training Camp</code>, <code>Under 23</code>, <code>Taipei City Mall</code>, dll), menyinkronkan paket <code>maps-popular</code>, memperbaiki rotasi map Bomb server bot, serta membatasi sapuan raycast map ber-skybox luas." },
      { tag: "UPGRADE", text: "<strong>Perombakan AI Bot Menjadi Taktis &amp; Menyebar (Anti-Rombongan)</strong> — Menghentikan bot berjalan berbaris dalam satu rombongan lewat penalti kepadatan jalur di A* dan pemisahan jarak antar rekan tim; memberi peran taktis nyata bagi <code>Flanker</code> (rute sisi kiri/kanan + flank suara tembakan), <code>Anchor</code> (jaga sudut sambil jongkok 2–4 detik), dan <code>Rusher</code>; mencari posisi berlindung pemutus garis pandang saat reload/HP kritis; serta koordinasi kawal/split site/retake di Bomb Mission." },
      { tag: "UPGRADE", text: "<strong>Ping Anti-Spike &amp; Pengukuran WebSocket RTT Lobby Langsung</strong> — Menambahkan jalur ping/pong WebSocket cepat langsung di <code>pb-server</code> agar lobby tidak lagi memicu permintaan HTTP <code>/api/ping</code> yang antre dengan aset UI pasca-match, menyaring gangguan frame hitch teardown 3D &amp; median 5 sampel untuk menghapus lonjakan ping palsu <code>200+ ms</code> selesai pertandingan, serta menghemat beban CPU server bot." },
    ],
  },
  {
    version: "v2.6.0",
    date: "4 Desember 2026",
    title: "Netcode, Go GC Zero-Stutter & Hit-Reg Precision v2.6.0 — TCP BBR, Pipeline Match Bebas Alokasi & 30Hz Anti-Rubberband",
    summary: "Audit menyeluruh server Go (pb-match & pb-server), kernel VPS, dan netcode klien untuk membereskan stuttering, spike GC, salah deteksi anti-cheat pada senjata Glacier/Shotgun/Quick-Change, serta rubber-banding koneksi mobile.",
    items: [
      { tag: "UPGRADE", text: "<strong>Server Go Zero-Alloc Relay &amp; Tuning GC Produksi</strong> — Menyingkirkan salinan buffer ganda per penerima di <code>pb-match</code>, mengenkripsi paket UDP-over-WS &amp; CMess langsung di stack/pool tanpa alokasi heap per paket, memindahkan log &amp; sinkronisasi HTTP internal keluar dari room mutex, melepaskan query PostgreSQL pasca-match ke luar lock room, serta menyetel <code>GOGC</code>/<code>GOMEMLIMIT</code> dan antrean non-blocking agar loop 2 vCPU bebas jeda GC." },
      { tag: "UPGRADE", text: "<strong>Koneksi Mobile Lebih Halus (TCP <code>BBR</code> + <code>30Hz</code> Jitter Buffer)</strong> — Mengaktifkan kendali kongesti kernel Linux <code>bbr</code> + <code>fq</code> agar packet loss jaringan seluler tidak memicu drop kecepatan mendadak, menaikkan pengiriman state klien ke <code>30 Hz</code> terkunci fase dengan buffer interpolasi berbasis jam pengirim (<code>75 ms</code>) agar paket TCP yang datang bersamaan tidak menyebabkan spike kecepatan &gt;14 m/s." },
      { tag: "FIX", text: "<strong>Akurasi Hit-Reg Senjata Glacier, Skin Ganda &amp; Combo Quick-Change</strong> — Membawa <code>weaponId</code> numerik asli langsung pada setiap event hit &amp; kill (termasuk seri Glacier yang sebelumnya tak terindeks oleh nama di <code>weapons.json</code>), sehingga tembakan Shotgun + cepat ganti senjata (<code>Q-Q</code>) tidak lagi salah terbaca sebagai jarak pisau maupun ditolak anti-cheat, plus auto-reconnect instan pada koneksi dedicated match yang sempat putus sesaat." },
    ],
  },
  {
    version: "v2.5.1",
    date: "4 Desember 2026",
    title: "Glacier Series Visual Polish v2.5.1 — Kill Message Emblem Resmi Glacier, Kill Feed Kristal & Shader Senjata Detail",
    summary: "Pembaruan visual total seri Xmas Glacier agar tampil identik dengan desain resmi Point Blank Glacier Series! Kill Message kini khusus aktif saat memakai senjata Glacier dengan emblem kristal es 6-sisi asli, Kill Feed bertema Glacier dengan crest salju & label warna khas, efek switch swirl orbital 1PV diperbaiki & dipercantik, serta shader senjata Glacier 3D baru yang menjaga detail besi asli sekaligus memproyeksikan keping salju & inti energi biru es.",
    items: [
      { tag: "UPGRADE", text: "<strong>Shader 3D Senjata Glacier Berdetail Tinggi (Triplanar Atlas 1024px)</strong> — Mempertahankan tekstur mekanik asli tiap senjata (sekrup, rel Picatinny, ventilasi, scope gelap &amp; ujung laras), menambahkan faset kristal biru safir-cobalt, tulang punggung putih frost mengilap, urat petir es menyala, inti energi biru-cyan pada bodi senjata, serta cap keping salju besar yang presisi di popor &amp; receiver tanpa distorsi." },
      { tag: "UPGRADE", text: "<strong>Emblem Kill Message Glacier Resmi (Khusus Senjata Glacier)</strong> — Menonaktifkan paksa tema global pada senjata biasa sehingga efek spesial ini eksklusif muncul saat kill memakai seri Glacier. Banner tengah kini memakai crest bintang es 6-sisi bersayap kristal &amp; keping salju bertingkat dengan tipografi miring metalik resmi: <code>HEADSHOT</code> (Emas), <code>DOUBLE KILL</code> (Merah-Oranye), <code>TRIPLE KILL</code> (Merah Menyala), dan <code>ULTRA KILL</code> (Merah Ruby + Aura Ungu-Biru)." },
      { tag: "UPGRADE", text: "<strong>Kill Feed <code>▶ KILLMESSAGE</code> &amp; Efek Switch Orbital 1PV</strong> — Kill Feed pojok kanan atas kini tampil tanpa kotak kaku memakai gradien biru es tembus pandang dengan ikon senjata bercahaya, teks status warna khusus di kanan, dan crest salju besar. Animasi swirl kristal + pita cahaya ganda saat switch senjata Glacier kini aktif mulus di semua slot termasuk <code>M1887 Glacier</code> &amp; <code>Butterfly Knife Glacier</code>." },
    ],
  },
  {
    version: "v2.5.0",
    date: "4 Desember 2026",
    title: "Native Game Feel & Combat Update v2.5.0 — Fix Frame Drop Shotgun & Quick-Change, Optimasi Engine/VRAM Mobile & APK Native 120Hz",
    summary: "Pembaruan menyeluruh rasa bermain native di HP! Mengatasi frame drop saat peluru Shotgun keluar dan saat combo Quick-Change (Q-Q / 1-3-1), pembebasan penuh VRAM 3D Lobby saat masuk match, jalur KTX2 Array Map WebGL2, kontrol sentuh nol-reflow + WebMessagePort, serta rilis Android APK v2.5.0 dengan dukungan refresh rate hingga 120Hz.",
    items: [
      { tag: "FIX", text: "<strong>Fix Frame Drop Shotgun &amp; Combo Quick-Change (<code>Q-Q</code> / <code>1-3-1</code>)</strong> — Memisahkan bitmask raycast Rapier WASM antara geometri map dan hitbox karakter agar 8–12 pellet Shotgun tidak menguji ulang ratusan ribu segitiga dinding di JS, membatasi decal &amp; tracer berlebih pasca-tembakan SG, menyatukan feedback audio/flinch/hitmarker multi-pellet per burst, menyingkirkan toggle lampu dinamis di HP, serta memasang cache <code>O(1)</code> viewmodel 1PV (tanpa kloning/shader ulang saat ganti senjata) dan menonaktifkan kloning senjata pada body bayangan 3PV." },
      { tag: "UPGRADE", text: "<strong>Paket Engine, WebGL2 KTX2 Array &amp; Pembebasan VRAM Mobile</strong> — Membebaskan konteks <code>WebGLRenderer</code> 3D preview lobby sepenuhnya saat pertandingan dimulai (dibuat ulang mulus saat kembali ke lobby), mengaktifkan <code>CompressedArrayTexture</code> <code>.ktx2</code> WebGL2 untuk merge map dan melepas mipmap CPU, mengoptimalkan shader langit mobile tanpa kalkulasi noise per piksel, mengunci tekstur 1PV tetap tajam penuh sambil memakai <code>models_lod</code> &amp; menonaktifkan detail map berlebih pada senjata/karakter 3PV lawan, serta memulihkan <code>camera.far</code> presisi." },
      { tag: "UPGRADE", text: "<strong>Paket Zero-Lag Touch HUD &amp; Jembatan <code>WebMessagePort</code></strong> — Meng-cache koordinat pusat joystick saat sentuhan awal sehingga geseran jari 120–240Hz tidak memicu layout reflow berulang, mengalihkan transisi tombol HUD ke properti murni compositor GPU, menekan polling gaya DOM tiap frame HUD, dan menghubungkan jalur <code>WebMessagePort</code> untuk Gyroscope serta mouse OTG bebas overhead <code>eval</code>." },
      { tag: "UPGRADE", text: "<strong>Rilis <code>PBNeon-Android.apk</code> v2.5.0 (90Hz/120Hz + Cache Tunggal 1.5 GB)</strong> — Menghapus lapisan offscreen ganda <code>LAYER_TYPE_HARDWARE</code> WebView agar render WebGL langsung ke kompositor sistem, meminta refresh rate layar tertinggi (<code>90Hz/120Hz</code>) secara otomatis, mengirimkan data Gyro via <code>WebMessagePort</code>, memperbesar cache disk aset menjadi <code>1.5 GB</code> dengan header <code>no-store</code> agar Chromium tidak menggandakan penyimpanan, serta menonaktifkan Service Worker duplikat saat berjalan di dalam APK." },
    ],
  },
  {
    version: "v2.4.0",
    date: "4 Desember 2026",
    title: "Major Stability & Item Update v2.4.0 — Cache Permanen Anti Re-Download, Fix Semua Item Tempur & Kosmetik, serta Anti-Leak Lintas Match",
    summary: "Pembaruan stabilitas dan perbaikan fitur menyeluruh! Aset CDN sekarang tersimpan permanen mode cache-first tanpa unduhan ulang tiap match, indeks penuh 15.600 tekstur KTX2 aktif, seluruh item tempur dan kupon kosmetik berfungsi penuh di server maupun UI Neon, serta penutupan memory/VRAM leak dan WebGL context recovery.",
    items: [
      { tag: "UPGRADE", text: "<strong>Cache Permanen <code>cache-first</code> &amp; Indeks Penuh <code>.ktx2</code> (15.600 Tekstur)</strong> — Mengubah strategi Service Worker aset biner CDN (<code>.glb</code>, <code>.ktx2</code>, <code>.dds</code>, <code>.png</code>, <code>.ogg</code>, <code>.wav</code>) ke <code>cache-first</code> sehingga map, senjata, karakter, dan suara yang sudah terunduh tidak di-request ulang tiap pindah match (bebas lonjakan ping &amp; hemat kuota), mendaftarkan seluruh tekstur <code>.ktx2</code> ke <code>asset-map.json</code>, menjaga query cache-buster manifest, dan otomatis memigrasi cache lama." },
      { tag: "FIX", text: "<strong>Aktivasi Penuh Seluruh Item Battle (<code>1050</code>) di Server &amp; UI</strong> — Memperbaiki aktivasi server <code>pb-go</code> dan sinkronisasi durasi inventaris untuk seluruh item tempur: <em>Quick Change Weapon</em>, <em>Quick Change Reload</em>, <em>Mega HP 5% &amp; 10%</em>, <em>Bullet Proof Vest / Vest Plus / Defense 90%</em>, <em>Hollow Point / Hollow Point Plus / FMJ / JackHollow</em>, <em>C4 Speed Kit</em>, <em>Flashbang Protect</em>, <em>Extra Grenade &amp; Extra Throw</em>, <em>Ammo Up 10% &amp; 40%</em>, <em>Quick Respawn 20%/30%/50%/100%</em>, dan <em>Invincible Time +1s</em>, lengkap dengan indikator <code>✓ Aktif</code> di Inventaris." },
      { tag: "BARU", text: "<strong>Popup Interaktif Lengkap Seluruh Kupon &amp; Kosmetik (<code>1052</code>) di UI Neon PC &amp; Mobile</strong> — Menambahkan modal interaktif penuh untuk <em>Ganti Nickname</em>, <em>Ganti Nama Clan</em>, <em>Fake Nickname</em>, <em>Fake Rank (Samaran Pangkat)</em>, <em>Warna Nickname</em>, <em>Warna Crosshair</em>, <em>Warna Chat/Border</em>, <em>Warna Api Muzzle Flash</em>, <em>Warna Nama Clan</em>, <em>Pemilih Emblem/Logo Clan 2 Lapis</em>, dan <em>PB Inspector (Cek Statistik Pemain)</em>." },
      { tag: "FIX", text: "<strong>Penutupan Memory/VRAM Leak Lintas Match &amp; WebGL Context Recovery</strong> — Memastikan seluruh skeleton/visual bot, helm jatuh (<code>HelmetDrops</code>), timer banner kill, dan cache ikon HUD dibersihkan tuntas setiap akhir match, menambahkan pemulihan otomatis <code>webglcontextlost</code> agar layar tidak macet hitam saat berpindah aplikasi di HP, retry otomatis pemuatan detail tekstur <code>.ktx2</code>, serta perampingan bundle produksi." },
    ],
  },
  {
    version: "v2.3.0",
    date: "4 Desember 2026",
    title: "Big Update v2.3.0 — Audio OGG Ringan, Fix Tekstur Mobile KTX2, Merge Draw Call & FPS Boost",
    summary: "Pembaruan besar efisiensi aset dan performa pertempuran! Unduhan audio jauh lebih hemat lewat format OGG Vorbis, perbaikan tekstur karakter/senjata/map di HP via KTX2 yang tetap tajam, penggabungan draw call map di GPU, serta perombakan besar HUD, animasi skeleton, dan culling visual 3PV agar FPS saat war di HP jauh lebih mulus tanpa menurunkan resolusi/pixel ratio.",
    items: [
      { tag: "BARU", text: "<strong>Audio OGG Vorbis (~80% Lebih Ringan) + Fallback WAV Otomatis</strong> — Seluruh audio pertempuran, langkah, radio, dan suara announcer memprioritaskan format <code>.ogg</code> untuk menghemat kuota &amp; mempercepat loading, dengan fallback otomatis ke <code>.wav</code> pada browser yang belum mendukung." },
      { tag: "FIX", text: "<strong>Perbaikan Tekstur Senjata, Karakter &amp; Map di HP + Download Aset</strong> — Memperbaiki tekstur yang sempat hilang/gelap di perangkat mobile melalui jalur transcode <code>KTX2</code> (<code>ETC1S/UASTC</code>) dan kalibrasi resolusi aset agar gambar tetap tajam tidak burik, sekaligus menyelaraskan paket fitur Download Aset." },
      { tag: "UPGRADE", text: "<strong>Merge Draw Call Map 8-Slot, Shader 3PV Ringan &amp; Filter Efek Mobile</strong> — Menggabungkan material map statis untuk GPU mobile hingga 8 slot tekstur per draw call, memakai shader karakter ringkas pada 3PV &amp; properti map, serta membatasi partikel/efek asap peluru &amp; kilatan muzzle 3PV di HP." },
      { tag: "UPGRADE", text: "<strong>Optimasi HUD Compositor &amp; Canvas2D Layar Penuh</strong> — Menghapus blur kaca (<code>backdrop-filter</code>) di pill FPS/Ping mobile, memindahkan efek darah layar ke komposit GPU tanpa redraw canvas tiap frame, mengubah crosshair standar ke DOM super ringan, memadatkan area canvas efek hit/granat ke tengah layar, dan mengatur minimap HP ke <code>10 Hz</code>." },
      { tag: "UPGRADE", text: "<strong>Gating Skeleton, Hitbox Sync &amp; Distance Culling 3PV (&gt;20 m)</strong> — Melewati update tulang <code>Skeleton</code> dan sinkronisasi Rapier saat karakter diam/pose tidak berubah, membekukan animasi mayat setelah jatuh, dan menyembunyikan aksesori kepala, bayangan lantai, serta laser 3PV di atas 20 m atau di belakang kamera (hitbox tetap 100% presisi &amp; <code>pixel ratio</code> cap <code>1.2x</code> tetap terjaga)." },
    ],
  },
  {
    version: "v2.2.1",
    date: "3 Desember 2026",
    title: "Balance Update v2.2.1 — Kapasitas Peluru Senjata Premium +50% & Bot Level 9–10",
    summary: "Pembaruan gameplay & tantangan pertempuran! Seluruh senjata mahal, Limited, VIP, dan seri Xmas Glacier mendapatkan peningkatan kapasitas peluru +50% (magasin & cadangan), serta tingkat kesulitan bot PvP dan AI Room dinaikkan ke Level 9–10.",
    items: [
      { tag: "UPGRADE", text: "<strong>Kapasitas Peluru Senjata Premium +50%</strong> — Magasin dan peluru cadangan untuk senjata mahal/Limited/VIP dan <code>Glacier Series</code> ditambah 50% (contoh: <code>30 → 45</code>, <code>50 → 75</code>, <code>5 → 8</code>, <code>8 → 12</code>), tampil sinkron di Shop, Inventory, dan dalam match." },
      { tag: "UPGRADE", text: "<strong>Difficulty Bot Dinaikkan ke Level 9–10</strong> — Kecerdasan dan akurasi bot di room PvP maupun default AI Room kini berjalan di <strong>Level 9–10</strong> untuk pertempuran yang lebih menantang." },
    ],
  },
  {
    version: "v2.2.0",
    date: "3 Desember 2026",
    title: "Edisi Spesial Xmas v2.2.0 — Glacier Series, Efek Switch Es, Kill Message Glacier & Fix Ikon Wraith/Hwarang",
    summary: "Selamat menyambut Edisi Spesial Natal! Hadir 8 senjata Glacier Series bercahaya kristal es & keping salju (termasuk T77 Glacier Single ↔ Dual Mode), efek swirl es saat switch senjata, Kill Message & Kill Feed bertema Glacier (HeadShot, Double Kill, Triple Kill, Ultra Kill), serta perbaikan ikon karakter Wraith dan Hwarang di Shop.",
    items: [
      { tag: "BARU", text: "<strong>Koleksi Xmas Glacier Series (8 Senjata)</strong> — Tersedia di Shop (<em>Limited &amp; Hot</em>), VIP Shop, dan kode redeem <code>GLACIERXMAS</code> / <code>XMAS2026</code>: <code>Kar98k TSR Glacier</code>, <code>Pindad SS3 Silence Glacier</code>, <code>T77 Glacier (Dual Mode)</code>, <code>AUG A3 Glacier</code>, <code>P90 Silence Glacier</code>, <code>Tactilite T2 Glacier</code>, <code>Butterfly Knife Glacier</code>, dan <code>M1887 Glacier</code>." },
      { tag: "BARU", text: "<strong>Efek Switch Senjata Glacier &amp; T77 Dual Mode</strong> — Ganti ke senjata Glacier memicu pusaran cincin es biru dan hujan keping salju. Khusus <code>T77 Glacier</code> bisa berganti antara mode Single dan Dual Wield (tombol <code>B</code> / Extension)." },
      { tag: "BARU", text: "<strong>Kill Message &amp; Kill Feed Tema Glacier</strong> — Banner tengah <code>HEADSHOT</code>, <code>DOUBLE KILL</code>, <code>TRIPLE KILL</code>, dan <code>ULTRA KILL</code> tampil dengan sayap kristal es &amp; keping salju bercahaya, disertai Kill Feed bersalju di kanan atas." },
      { tag: "FIX", text: "<strong>Perbaikan Ikon Karakter Wraith &amp; Hwarang di Shop</strong> — Memperbaiki fallback ukuran atlas karakter 512×512 untuk sheet <code>item_cha_27</code> dan <code>item_cha_42</code> agar potret Rica/Chou Wraith &amp; ViperRed/KeenEyes Hwarang tampil proporsional." },
    ],
  },
  {
    version: "v2.1.0",
    date: "3 Desember 2026",
    title: "Update v2.1.0 — Kontrol Recoil & Scope Lebih Natural, Konsistensi HUD Mobile, Optimasi HUD & Ikon Senjata V3.123",
    summary: "Pembaruan kenyamanan tembak dan kestabilan antarmuka! Getaran kamera hip-fire diredam sambil menjaga goyang napas & hentakan optik yang natural saat scope, posisi HUD Mobile antara editor dan match kini seragam, tombol Jongkok & Jalan Pelan tetap responsif di layout lama, update HUD in-game dioptimalkan, serta ikon senjata V3.123 (termasuk Pindad SS3 Silence) tampil lengkap tanpa fallback pink.",
    items: [
      { tag: "UPGRADE", text: "<strong>Kontrol Recoil, Getaran Kamera &amp; Scope Lebih Natural</strong> — Meredam getaran kamera hip-fire dan hit shake agar bidikan tetap stabil, ditambah efek <em>breathing sway</em> halus saat scope (mengikuti posisi diam, jongkok, dan bergerak) serta hentakan optik terpusat tanpa menggeser titik bidik." },
      { tag: "FIX", text: "<strong>Konsistensi Posisi HUD Mobile (Editor ↔ Match) &amp; Tombol Jongkok/Jalan Pelan</strong> — Menyamakan perhitungan koordinat editor HUD dan match sehingga selisih posisi kontrol di bawah 1 px, memperbaiki respons tombol <em>Jongkok</em> dan <em>Jalan Pelan</em> pada layout lama, serta menambahkan fallback posisi aman agar tombol tidak keluar layar atau bertumpukan." },
      { tag: "UPGRADE", text: "<strong>Optimasi Update HUD In-Game</strong> — Panel HP, amunisi, skor, dan timer kini hanya digambar ulang saat nilai tampilannya berubah sehingga mengurangi beban pembaruan HUD selama pertandingan." },
      { tag: "FIX", text: "<strong>Ikon Senjata V3.123 di HUD In-Game &amp; Perbaikan Placeholder UI</strong> — Menghubungkan peta ikon <code>v12-map.json</code> ke killfeed HUD dan preload match untuk seri <code>Pindad SS3</code> / <code>Pindad SS3 Silence</code> serta senjata baru lainnya, menambah retry otomatis pemuatan katalog ikon, dan mengganti placeholder UI pink menjadi netral." },
    ],
  },
  {
    version: "v2.0.0",
    date: "2 Desember 2026",
    title: "Major Release v2.0.0 — Server Match VPS Terpisah, Download Aset Minimalis, Clear Cache Total & Fix Match PvP",
    summary: "Pembaruan besar v2.0.0! Gameplay match kini berjalan di dedicated VPS terpisah agar ping lebih rendah, unduhan aset dibagi menjadi paket modular (bisa pilih Paket Utama Minimalis saja), Clear Cache Total + auto-reload versi terbaru, perbaikan match PvP/ready/countdown, penyimpanan HUD Mobile ke akun, serta popup aksi pemain di Ready Room.",
    items: [
      { tag: "UPGRADE", text: "<strong>Dedicated Match VPS Terpisah (<code>match.example.com</code>)</strong> — Lalu lintas gameplay match dipisah ke server VPS khusus ber-latency rendah sementara aset, lobi, dan bot tetap di server utama." },
      { tag: "BARU", text: "<strong>Download Aset Modular / Minimalis</strong> — Unduhan aset sekarang dipisah per kategori (<em>Paket Utama Minimalis</em>, <em>Map Populer</em>, <em>UI Lengkap</em>, <em>Karakter &amp; Perlengkapan</em>, <em>Map Tambahan</em>, dan <em>Model 3D Senjata</em>) lengkap dengan ukuran per paket, progres bar, dan tombol hapus per paket." },
      { tag: "BARU", text: "<strong>Bersihkan Cache Total &amp; Auto-Reload Versi Terbaru</strong> — Tersedia tombol <strong>Bersihkan Cache Total</strong> di Pengaturan dan Manajer Aset untuk menghapus seluruh cache Service Worker, web storage cache, dan cache disk Android APK (akun &amp; layout HUD tetap aman), plus pembersihan otomatis cache lama v1.x saat naik ke v2.0.0 dan auto-reload build terbaru." },
      { tag: "FIX", text: "<strong>Perbaikan Match PvP, Ready &amp; Countdown</strong> — Memperbaiki bug hitungan mundur yang mendadak batal dengan pesan <em>\"ada player belum ready\"</em>, validasi kesiapan tim lawan di mode Bomb/FFA, fallback ke dedicated match agar tidak nyangkut ke P2P, timeout loading lebih longgar (45 detik), serta pesan notifikasi Bahasa Indonesia yang lebih jelas." },
      { tag: "FIX", text: "<strong>HUD Mobile Tersimpan ke Akun &amp; Lebih Stabil</strong> — Layout HUD Mobile &amp; Virtual Key Mapping sekarang tersimpan permanen ke server akun dengan 3 lapis cadangan lokal, plus perbaikan tombol stuck saat geser dan batas area editor." },
      { tag: "BARU", text: "<strong>Popup Aksi Pemain di Ready Room</strong> — Klik nama pemain lain di room (PC maupun HP) untuk <em>Lihat Info</em>, <em>Tambah Teman</em>, <em>Bisik</em>, <em>Undang ke Klan</em>, serta kontrol Host (<em>Jadikan Host / Keluarkan</em>)." },
      { tag: "UPGRADE", text: "<strong>PB Neon / NEON PLAY Android APK v2.0.0</strong> — Pembaruan bridge clear cache native, pembersihan cache otomatis lintas versi, dan sinkronisasi versi major v2.0.0." },
    ],
  },
  {
    version: "v1.0.0",
    date: "1 Desember 2026",
    title: "Major Release — PB Neon 1.0: P90 Neon Limited, Toko & Inventaris Baru, Channel PC vs Mobile & Logo Resmi",
    summary: "Tonggak rilis besar v1.0.0! Hadir dengan PB Neon UI lengkap untuk PC & HP Landscape, desain ulang Katalog Toko & Inventaris yang lega, pemisahan channel PC vs Mobile bernama khusus, pengembalian logo brand/pangkat/title resmi, serta senjata Edisi Terbatas P90 Neon.",
    items: [
      { tag: "BARU", text: "<strong>P90 Neon (Limited) + 10 Senjata Native di VIP Shop</strong> — Hadir senjata Edisi Terbatas <code>P90 Neon (Limited)</code> bercahaya Cyber Cyan–Magenta (VIP Shop &amp; kode redeem <code>P90NEON</code>) bersama <code>AK-47 SOPMOD GRS</code>, <code>FAMAS G2 Scope</code>, <code>Kriss S.V PBTN</code>, <code>Kriss Vector SV</code>, <code>Cheytac GRS</code>, <code>M1887 GRS</code>, <code>MK46 SteadyAim</code>, <code>Glock18 Gold</code>, <code>BoneKnife GRS</code>, dan <code>Compound Bow Blue Arrow</code>." },
      { tag: "UPGRADE", text: "<strong>Desain Ulang Katalog Toko &amp; Inventaris</strong> — Bar atas diringkas menjadi 1 baris agar daftar item tampil lega di PC &amp; HP, dilengkapi label hijau <code>✓ Dimiliki</code> di Toko, tap langsung untuk beli, serta strip 5 slot senjata aktif di bagian atas Inventaris." },
      { tag: "BARU", text: "<strong>Pemisahan Channel PC vs Mobile Bernama Khusus</strong> — Channel 1–5 (<em>PC — Jakarta 1/2, Nusantara, Kompetitif, Latihan</em>) khusus PC, Channel 6–9 (<em>Mobile — Arena 1/2, Santai, Pro</em>) khusus HP, dan Channel 10–11 (<em>Cross-Play / Clan War</em>) untuk mabar lintas perangkat." },
      { tag: "FIX", text: "<strong>Kembalikan Logo Brand, Pangkat &amp; Emblem Title</strong> — Logo resmi PB Neon, ikon pangkat asli di Lobby/Ready Room/Profil/Klan/Hasil Match, serta emblem Title kini tampil penuh menggantikan teks polos." },
      { tag: "UPGRADE", text: "<strong>Loading Screen HD, Atur HUD In-Match &amp; Optimasi Combat</strong> — Artwork map HD penuh, editor kontrol HUD langsung dari menu pause (ESC), penghitung FPS in-game dihilangkan agar lebih bersih, penyeimbangan recoil, serta pengurangan efek darah, langkah jauh, selongsong, dan detail 3PV untuk FPS maksimal." },
    ],
  },
  {
    version: "v0.3.4",
    date: "1 Desember 2026",
    title: "PB Neon UI (PC & Mobile), Loading Screen HD, Atur HUD In-Match & Optimasi Combat",
    summary: "Tampilan PB Neon baru untuk PC & HP Landscape, switch 1-klik ke UI Lama, loading screen HD baru, pengaturan HUD dari dalam match, penyeimbangan recoil, serta optimasi FPS & fix cache map.",
    items: [
      { tag: "BARU", text: "<strong>PB Neon UI &amp; Mode Mobile Landscape Terpisah</strong> — Desain modern baru dengan shell khusus PC 16:9 dan HP Landscape (rail tipis, Ready Room lega, chat drawer geser) agar tidak sempit di layar HP." },
      { tag: "BARU", text: "<strong>Switch 1-Klik UI Neon ↔ UI Lama (Classic)</strong> — Tombol pindah tema tersedia langsung di header. Skala widescreen UI Lama juga diperbesar agar lebih jelas dibaca." },
      { tag: "BARU", text: "<strong>Loading Screen PB Neon &amp; 10 Artwork Map HD</strong> — Layar loading penuh bergaya modern dengan latar HD baru untuk map populer tanpa menutupi tampilan." },
      { tag: "BARU", text: "<strong>Atur HUD Langsung dari Dalam Match</strong> — Menu pause (ESC) kini memiliki tombol <strong>Atur HUD</strong> untuk menggeser/ubah ukuran tombol sentuh dan gyroscope tanpa keluar pertandingan." },
      { tag: "UPGRADE", text: "<strong>Optimasi Performa &amp; Audio Pertempuran</strong> — Menghapus efek darah, suara desah, serta efek &amp; suara selongsong peluru jatuh; memperkecil radius suara langkah kaki pemain lain, intensitas ledakan bom, percikan api, serta detail 3PV karakter &amp; senjata agar FPS makin tinggi tanpa mengurangi detail map maupun senjata 1PV." },
      { tag: "UPGRADE", text: "<strong>Penyeimbangan Recoil &amp; Spread</strong> — Recoil dan sebaran tembakan dinaikkan kembali mendekati standar klasik Point Blank agar kontrol senjata tetap menantang." },
      { tag: "UPGRADE", text: "<strong>Tampilan In-Game Lebih Bersih</strong> — Penghapusan penghitung FPS di pojok kanan atas saat match (indikator Ping tetap aktif)." },
      { tag: "FIX", text: "<strong>Fix Stuck Loading 97% &amp; Cache Map Tanpa Download Pack</strong> — Memperbaiki cache Service Worker (<code>pb-runtime-assets-v2</code>) dan batas timeout agar map selalu termuat normal meskipun player belum mengunduh pack aset." },
    ],
  },
  {
    version: "v0.3.3",
    date: "1 Desember 2026",
    title: "Perbaikan PvP, Hadiah Shop & Kontrol HP",
    summary: "Start room PvP, kirim hadiah senjata, dan hadiah Title Major diperbaiki. Di HP, layout HUD kini bisa diatur dalam layar penuh.",
    items: [
      { tag: "FIX", text: "<strong>Start room PvP</strong> — Memperbaiki alur mulai dan masuk match saat kedua tim siap, termasuk untuk room 1v1." },
      { tag: "FIX", text: "<strong>Hadiah senjata</strong> — Memperbaiki pengiriman dan penukaran hadiah lewat menu Komunitas → Pesan. Nama item dan notifikasi hadiah juga diperbarui." },
      { tag: "FIX", text: "<strong>Hadiah Title Major</strong> — Lima baret permanen diberikan lewat Title Major, termasuk untuk pemain yang sudah membuka title tetapi belum menerima baretnya." },
      { tag: "UPGRADE", text: "<strong>Baret &amp; katalog Shop</strong> — Ikon, tampilan 3D, dan deskripsi efek baret diperbaiki. Baret memberi Quick Change dan Fast Reload saat dipakai. Pilihan item, harga, dan durasi di Shop disesuaikan." },
      { tag: "BARU", text: "<strong>Tembak Kiri &amp; editor HUD layar penuh</strong> — Tombol tembak kiri bisa diaktifkan atau disembunyikan. Posisi dan ukuran tombol bisa diatur langsung di editor HUD." },
      { tag: "FIX", text: "<strong>Tampilan lobby &amp; match di HP</strong> — Zoom preview karakter dan skala lobby disesuaikan. Nickname di match diperkecil dan panel Mission Card disembunyikan." },
      { tag: "UPGRADE", text: "<strong>Recoil senjata</strong> — Hentakan bidikan dan pelebaran crosshair saat menembak dikurangi." },
      { tag: "UPGRADE", text: "<strong>Saldo awal &amp; bonus redeem</strong> — Akun baru mulai dengan 25.000 Gold dan 5.000 Cash. Bonus Gold pada beberapa kode redeem disesuaikan." },
      { tag: "UPGRADE", text: "<strong>Unduhan Android</strong> — Tombol di portal membuka halaman unduhan APK PB Neon." },
    ],
  },
  {
    version: "v0.3.2",
    date: "30 November 2026",
    title: "Tembakan Lebih Konsisten & Efek Item Diperbarui",
    summary: "Tempo tembakan tetap konsisten saat FPS turun. Ganti senjata dan isi peluru juga lebih responsif.",
    items: [
      { tag: "FIX", text: "<strong>Timer granat dan C4</strong> — Ledakan, pemasangan, dan penjinakan tetap mengikuti waktunya saat FPS turun." },
      { tag: "FIX", text: "<strong>Q/Q &amp; bidik cepat</strong> — Tekanan tombol yang berurutan cepat tetap terbaca." },
      { tag: "UPGRADE", text: "<strong>Skull Gold Beret</strong> — Pakai beret ini untuk ganti senjata dan isi peluru lebih cepat." },
      { tag: "FIX", text: "<strong>Amunisi spesial</strong> — Efek damage, akurasi, dan kecepatan gerak sekarang sesuai keterangan item." },
      { tag: "BARU", text: "<strong>C4 Speed Kit di Shop</strong> — Pasang dan jinakkan bom lebih cepat." },
      { tag: "FIX", text: "<strong>Helm di mode Chaos</strong> — Helm tetap bisa menahan headshot. Tembakan yang menembus helm mengikuti damage mode Chaos." },
      { tag: "FIX", text: "<strong>Decoy Bomb</strong> — Kini meniru suara tembakan K-2 dari tempat granat berhenti." },
      { tag: "FIX", text: "<strong>Ambil senjata jatuh</strong> — Bisa langsung pungut senjata di arena tanpa membeli item khusus." },
    ],
  },
  {
    version: "v0.3.1",
    date: "29 November 2026",
    title: "Fix Add Friend, Sinkron Match 16/16, Lobby Rapi & Tampilan HP",
    summary: "Perbaikan fitur pertemanan, sinkronisasi jumlah & nama pemain di scoreboard match, urutan room yang lebih mudah dicari, dan tampilan header HP yang ringkas.",
    items: [
      {
        tag: "FIX",
        text: "<strong>Fitur Add Friend &amp; Daftar Teman</strong> — Kirim permintaan pertemanan (Add Friend), terima, hapus teman, serta status online/lobby/room kini berfungsi normal.",
      },
      {
        tag: "FIX",
        text: "<strong>Sinkronisasi Daftar Pemain di Match</strong> — Jumlah pemain dan nickname di scoreboard dalam game kini tampil penuh dan sama persis dengan yang terlihat di Ready Room.",
      },
      {
        tag: "UPGRADE",
        text: "<strong>Lobby Room Lebih Rapi &amp; Mudah Cari Room Teman</strong> — Jumlah room publik dirapikan dan room yang dibuat pemain otomatis muncul di urutan paling atas.",
      },
      {
        tag: "FIX",
        text: "<strong>Header &amp; Tombol LITE Ringkas di HP</strong> — Menu PB Neon Hub di layar HP diringkas menjadi tombol kompak agar nomor Room ID tidak lagi tertutup.",
      },
    ],
  },
  {
    version: "v0.3.0",
    date: "29 November 2026",
    title: "Rebrand PB Neon, Server Neon ID, Match 8v8 Penuh, HUD 1-per-1 & Fix Rank/Title",
    summary: "Transformasi resmi ke PB Neon dengan satu server utama Neon ID, match 8v8 penuh, pengaturan ukuran tombol HUD per tombol, dan naik pangkat real-time.",
    items: [
      {
        tag: "BARU",
        text: "<strong>Rebrand Resmi ke PB Neon &amp; 1 Server Neon ID</strong> — Kini semua pemain berkumpul di satu server utama <strong>Neon ID</strong> (dengan sub-channel tetap lengkap) agar lobby dan match makin ramai!",
      },
      {
        tag: "UPGRADE",
        text: "<strong>Match 8v8 Penuh &amp; Pertandingan Lebih Kompetitif</strong> — Room 16 slot terisi penuh hingga 8v8 dengan tempo pertempuran lebih cepat dan responsif.",
      },
      {
        tag: "BARU",
        text: "<strong>Atur Ukuran Tombol HUD Mobile 1-per-1</strong> — Sekarang bisa pilih tiap tombol satu per satu di Pengaturan HUD Mobile untuk dibesarkan/dikecilkan (<code>55%–180%</code>), geser posisi, dan langsung aktif tanpa restart match.",
      },
      {
        tag: "FIX",
        text: "<strong>Naik Pangkat (Rank) Real-Time &amp; Buka Title Langsung</strong> — Perbaikan sinkronisasi EXP → Rank langsung setelah match selesai atau selesai misi (tanpa perlu relog), sehingga Title berbasis pangkat bisa langsung diambil.",
      },
      {
        tag: "BARU",
        text: "<strong>Kode Redeem Baru <code>PBNEON2026</code></strong> — Klaim AUG A3 E-Sport (3 Hari) + 2.500 Gold di PB Neon Hub!",
      },
    ],
  },
  {
    version: "v0.2.0",
    date: "29 November 2026",
    title: "Update Sinkronisasi Match, Inventory Shop & Gyroscope Mobile",
    summary: "Perbaikan besar sinkronisasi inventory, kesamaan nickname di lobby & battle, arah gyroscope HP, dan tampilan login yang lebih ringkas.",
    items: [
      {
        tag: "UPGRADE",
        text: "<strong>Nickname In-Game = Nickname Lobby</strong> — Nama pemain saat bertanding kini sama persis dengan yang tampil di lobby &amp; ready room.",
      },
      {
        tag: "FIX",
        text: "<strong>Pembelian Senjata Langsung Masuk Inventory</strong> — Beli senjata atau karakter di Shop, VIP Shop, Redeem Kode, Random Box, dan hadiah misi kini langsung sinkron otomatis ke Inventory tanpa perlu relog.",
      },
      {
        tag: "FIX",
        text: "<strong>Perbaikan Arah Gyroscope HP</strong> — Memperbaiki sumbu gyroscope Android yang sebelumnya terbalik (goyang kanan-kiri jadi naik-turun) dan menambah tombol <strong>Tukar Sumbu Gyro (X↔Y)</strong> di Pengaturan HUD Mobile.",
      },
      {
        tag: "FIX",
        text: "<strong>Popup Login Lebih Bersih</strong> — Field Email kini hanya tampil saat Daftar Akun Baru, dan login mendukung username minimal 3 karakter.",
      },
      {
        tag: "UPGRADE",
        text: "<strong>Katalog VIP Shop Diperbarui</strong> — Sniper VIP kini menggunakan <strong>Cheytac M200 PBIC 2015 (3 Hari)</strong>.",
      },
      {
        tag: "UPGRADE",
        text: "<strong>Navigasi Lebih Ringkas</strong> — Merapikan menu Portal &amp; Hub agar langsung fokus ke Lobby dan pertandingan.",
      },
    ],
  },
  {
    version: "v0.1.0",
    date: "Rilis Awal",
    title: "Rilis Perdana PB Neon",
    summary: "Point Blank klasik 3D langsung di browser PC & HP Android/iOS tanpa install berat.",
    items: [
      {
        tag: "BARU",
        text: "<strong>Event EXP ×250 &amp; VIP Shop 3 Hari</strong> — Naik pangkat lebih cepat dan akses senjata unggulan dengan harga terjangkau.",
      },
      {
        tag: "BARU",
        text: "<strong>Mode LITE &amp; Kontrol Mobile</strong> — Dukungan FPS tinggi untuk perangkat spek ringan serta kontrol sentuh &amp; gyroscope untuk bermain di HP.",
      },
    ],
  },
];

function tagStyle(tag: ChangelogItem["tag"]): string {
  if (tag === "BARU") return "background:rgba(34,197,94,0.18);border:1px solid rgba(74,222,128,0.45);color:#86efac;";
  if (tag === "UPGRADE") return "background:rgba(245,196,81,0.18);border:1px solid rgba(245,196,81,0.5);color:#f5c451;";
  return "background:rgba(56,189,248,0.18);border:1px solid rgba(56,189,248,0.45);color:#7dd3fc;";
}

export function renderChangelogHtml(): string {
  return CHANGELOG_ENTRIES.map((entry) => {
    const rows = entry.items
      .map(
        (it) => `
          <div style="display:flex;align-items:flex-start;gap:10px;padding:8px 0;border-top:1px solid rgba(255,255,255,0.06);">
            <span style="flex:0 0 auto;min-width:68px;text-align:center;font-size:11px;font-weight:800;letter-spacing:0.04em;padding:3px 7px;border-radius:4px;${tagStyle(it.tag)}">${it.tag}</span>
            <div style="font-size:14px;line-height:1.5;color:#e2e8f0;">${it.text}</div>
          </div>`
      )
      .join("");

    return `
      <div style="background:rgba(20,28,42,0.88);border:1px solid rgba(255,255,255,0.12);border-radius:8px;padding:14px;margin-bottom:12px;">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:6px;">
          <div style="display:flex;align-items:center;gap:8px;">
            <span style="font-size:13px;font-weight:900;padding:3px 9px;border-radius:4px;background:rgba(245,196,81,0.2);border:1px solid rgba(245,196,81,0.5);color:#f5c451;">${entry.version}</span>
            <strong style="font-size:15px;color:#f8fafc;">${entry.title}</strong>
          </div>
          <span style="font-size:12px;color:#94a3b8;">${entry.date}</span>
        </div>
        <div style="font-size:13px;line-height:1.5;color:#cbd5e1;margin-bottom:8px;">${entry.summary}</div>
        ${rows}
      </div>`;
  }).join("");
}

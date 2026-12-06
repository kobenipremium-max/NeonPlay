//! Static Point Blank catalog, rank, map, mode, title, and mission tables
//! ported from `PBLabs` (`helpers.ts`, `itemNames.ts`, `itemInfo.ts`, `roomModes.ts`, `titleData.ts`, `missionData.ts`).

pub const PB_RANK_NAMES: [&str; 56] = [
    "Trainee",
    "Senior Trainee",
    "Private",
    "Corporal",
    "Sergeant",
    "Staff Sgt. Grade 1",
    "Staff Sgt. Grade 2",
    "Staff Sgt. Grade 3",
    "Sgt. 1st Class Grade 1",
    "Sgt. 1st Class Grade 2",
    "Sgt. 1st Class Grade 3",
    "Sgt. 1st Class Grade 4",
    "Master Sgt. Grade 1",
    "Master Sgt. Grade 2",
    "Master Sgt. Grade 3",
    "Master Sgt. Grade 4",
    "Master Sgt. Grade 5",
    "2nd Lt. Grade 1",
    "2nd Lt. Grade 2",
    "2nd Lt. Grade 3",
    "2nd Lt. Grade 4",
    "1st Lt. Grade 1",
    "1st Lt. Grade 2",
    "1st Lt. Grade 3",
    "1st Lt. Grade 4",
    "1st Lt. Grade 5",
    "Captain Grade 1",
    "Captain Grade 2",
    "Captain Grade 3",
    "Captain Grade 4",
    "Captain Grade 5",
    "Major Grade 1",
    "Major Grade 2",
    "Major Grade 3",
    "Major Grade 4",
    "Major Grade 5",
    "Lt. Col. Grade 1",
    "Lt. Col. Grade 2",
    "Lt. Col. Grade 3",
    "Lt. Col. Grade 4",
    "Lt. Col. Grade 5",
    "Colonel Grade 1",
    "Colonel Grade 2",
    "Colonel Grade 3",
    "Colonel Grade 4",
    "Colonel Grade 5",
    "Brigadier",
    "Major General",
    "Lt. General",
    "General",
    "Commander",
    "Hero",
    "Rank 52",
    "Game Master",
    "Moderator",
    "VIP",
];

pub fn rank_name(rank: u32) -> &'static str {
    let idx = (rank as usize).min(PB_RANK_NAMES.len() - 1);
    PB_RANK_NAMES[idx]
}

pub const RANK_EXP: [u64; 52] = [
    0, 2000, 5000, 9000, 14000, 21000, 30000, 41000, 54000, 70000, 90000, 114000, 142000, 175000,
    213000, 257000, 307000, 365000, 430000, 505000, 590000, 685000, 790000, 910000, 1045000,
    1195000, 1365000, 1555000, 1765000, 1995000, 2245000, 2520000, 2820000, 3150000, 3510000,
    3900000, 4325000, 4785000, 5285000, 5825000, 6405000, 7035000, 7715000, 8450000, 9240000,
    10100000, 12000000, 15000000, 20000000, 28000000, 40000000, 60000000,
];

pub fn exp_progress_pct(exp: u64, rank: u32) -> u8 {
    let r = (rank as usize).min(51);
    if r >= 51 {
        return 100;
    }
    let base = RANK_EXP[r];
    let next = RANK_EXP[r + 1];
    let need = next.saturating_sub(base).max(1);
    let cur = exp.saturating_sub(base);
    ((cur.saturating_mul(100)) / need).min(100) as u8
}

pub const NICK_COLORS: [[u8; 3]; 11] = [
    [255, 255, 255],
    [121, 23, 0],
    [227, 96, 0],
    [255, 211, 3],
    [196, 213, 0],
    [128, 217, 0],
    [32, 171, 0],
    [3, 181, 255],
    [0, 96, 227],
    [0, 35, 107],
    [115, 37, 117],
];

pub const CROSSHAIR_COLORS: [[u8; 3]; 11] = NICK_COLORS;

pub const CLAN_MARK_USER_COLORS: [[u8; 4]; 11] = [
    [255, 255, 255, 255],
    [121, 23, 0, 255],
    [227, 96, 0, 255],
    [255, 211, 3, 255],
    [196, 213, 0, 255],
    [128, 217, 0, 255],
    [32, 171, 0, 255],
    [3, 181, 255, 255],
    [0, 96, 227, 255],
    [0, 35, 107, 255],
    [115, 37, 117, 255],
];

pub const CLAN_MARK_BACK_IMAGE_COUNT: u8 = 27;
pub const CLAN_MARK_SHAPE_IMAGE_COUNT: u8 = 81;
pub const CLAN_MARK_COLOR_COUNT: u8 = 10;

#[derive(Debug, Clone, Copy)]
pub struct MapDef {
    pub map_id: u8,
    pub slug: &'static str,
    pub name: &'static str,
    pub max_players: u8,
}

pub const AVAILABLE_MAPS: &[MapDef] = &[
    MapDef { map_id: 4, slug: "nstation", name: "M. Station", max_players: 16 },
    MapDef { map_id: 36, slug: "metro", name: "Metro", max_players: 16 },
    MapDef { map_id: 1, slug: "portakaba", name: "Port Akaba", max_players: 16 },
    MapDef { map_id: 2, slug: "redrock", name: "Red Rock", max_players: 16 },
    MapDef { map_id: 5, slug: "easternroad", name: "Eastern Road", max_players: 16 },
    MapDef { map_id: 7, slug: "crackdown", name: "Crackdown", max_players: 8 },
    MapDef { map_id: 9, slug: "saintmansion", name: "Saint Mansion", max_players: 16 },
    MapDef { map_id: 10, slug: "uptown", name: "Uptown", max_players: 16 },
    MapDef { map_id: 12, slug: "burninghall", name: "Burning Hall", max_players: 16 },
    MapDef { map_id: 13, slug: "downtown", name: "Downtown", max_players: 16 },
    MapDef { map_id: 14, slug: "luxville", name: "Luxville", max_players: 16 },
    MapDef { map_id: 15, slug: "blowcity", name: "Blow City", max_players: 16 },
    MapDef { map_id: 16, slug: "stormtube", name: "Stormtube", max_players: 16 },
    MapDef { map_id: 17, slug: "breakdown", name: "Breakdown", max_players: 16 },
    MapDef { map_id: 18, slug: "trainingcamp", name: "Training Camp", max_players: 16 },
    MapDef { map_id: 20, slug: "midtown", name: "Midtown", max_players: 16 },
    MapDef { map_id: 23, slug: "sandstorm", name: "Sandstorm", max_players: 16 },
    MapDef { map_id: 29, slug: "outpost", name: "Outpost", max_players: 16 },
    MapDef { map_id: 42, slug: "hospital", name: "Hospital", max_players: 16 },
    MapDef { map_id: 51, slug: "helispot", name: "Helispot", max_players: 16 },
    MapDef { map_id: 52, slug: "blackpanther", name: "Black Panther", max_players: 16 },
    MapDef { map_id: 67, slug: "safari", name: "Safari", max_players: 16 },
];

pub fn map_name_by_id(map_id: u8) -> String {
    AVAILABLE_MAPS
        .iter()
        .find(|m| m.map_id == map_id)
        .map(|m| m.name.to_string())
        .unwrap_or_else(|| format!("Map {map_id}"))
}

pub fn map_slug_by_id(map_id: u8) -> &'static str {
    AVAILABLE_MAPS
        .iter()
        .find(|m| m.map_id == map_id)
        .map(|m| m.slug)
        .unwrap_or("nstation")
}

#[derive(Debug, Clone, Copy)]
pub struct RoomModeDef {
    pub label: &'static str,
    pub rule: u8,
    pub stage: u8,
    pub room_type: u8,
    pub weapons_flag: u16,
    pub is_ai: bool,
    pub is_rounds: bool,
}

pub const ROOM_MODES: &[RoomModeDef] = &[
    RoomModeDef { label: "Deathmatch", rule: 0, stage: 1, room_type: 4, weapons_flag: 0x1ff, is_ai: false, is_rounds: false },
    RoomModeDef { label: "Sniper Mode", rule: 0, stage: 96, room_type: 4, weapons_flag: 79, is_ai: false, is_rounds: false },
    RoomModeDef { label: "Shotgun Mode", rule: 0, stage: 128, room_type: 4, weapons_flag: 143, is_ai: false, is_rounds: false },
    RoomModeDef { label: "Knuckle / Pisau", rule: 0, stage: 224, room_type: 4, weapons_flag: 2, is_ai: false, is_rounds: false },
    RoomModeDef { label: "HeadHunter", rule: 32, stage: 0, room_type: 4, weapons_flag: 0x1ff, is_ai: false, is_rounds: false },
    RoomModeDef { label: "Chaos Mode", rule: 80, stage: 0, room_type: 4, weapons_flag: 0x1ff, is_ai: false, is_rounds: false },
    RoomModeDef { label: "Lawan Bot (AI)", rule: 0, stage: 2, room_type: 4, weapons_flag: 0x1ff, is_ai: true, is_rounds: false },
    RoomModeDef { label: "Bomb Mission", rule: 128, stage: 1, room_type: 8, weapons_flag: 0x1ff, is_ai: false, is_rounds: true },
    RoomModeDef { label: "Bomb Sniper", rule: 128, stage: 96, room_type: 8, weapons_flag: 79, is_ai: false, is_rounds: true },
    RoomModeDef { label: "Bomb Shotgun", rule: 128, stage: 128, room_type: 8, weapons_flag: 143, is_ai: false, is_rounds: true },
    RoomModeDef { label: "Destroy (Sabotase)", rule: 128, stage: 1, room_type: 12, weapons_flag: 0x1ff, is_ai: false, is_rounds: true },
    RoomModeDef { label: "Defence", rule: 128, stage: 1, room_type: 20, weapons_flag: 0x1ff, is_ai: false, is_rounds: true },
];

pub const KILLS_TABLE: [u16; 9] = [15, 30, 50, 60, 80, 100, 120, 140, 160];
pub const TIMES_MIN_TABLE: [u16; 11] = [3, 3, 3, 5, 7, 5, 10, 15, 20, 25, 30];
pub const ROUNDS_TABLE: [u16; 6] = [1, 2, 3, 5, 7, 9];

pub fn mode_label(rule: u8, stage: u8, room_type: u8) -> String {
    ROOM_MODES
        .iter()
        .find(|m| m.rule == rule && m.stage == stage && m.room_type == room_type)
        .map(|m| m.label.to_string())
        .unwrap_or_else(|| {
            if room_type == 8 {
                "Bomb Mission".to_string()
            } else if room_type == 12 {
                "Destroy".to_string()
            } else if room_type == 20 {
                "Defence".to_string()
            } else if stage == 2 || stage == 4 || stage == 6 {
                "Lawan Bot (AI)".to_string()
            } else {
                "Deathmatch".to_string()
            }
        })
}

pub fn condition_text(kill_time: u8, room_type: u8) -> String {
    let is_rounds = matches!(room_type, 8 | 12 | 16 | 20 | 32);
    let low = (kill_time & 0x0f) as usize;
    let high = ((kill_time >> 4) & 0x0f) as usize;
    let mins = TIMES_MIN_TABLE.get(high).copied().unwrap_or(10);
    if is_rounds {
        let r = ROUNDS_TABLE.get(low).copied().unwrap_or(3);
        format!("{r} Ronde / {mins} Menit")
    } else {
        let k = KILLS_TABLE.get(low).copied().unwrap_or(60);
        format!("{k} Kill / {mins} Menit")
    }
}

pub const GLACIER_WEAPON_IDS: &[u32] = &[103914, 104120, 105991, 106270, 202180, 301499];
pub const NEON_WEAPON_IDS: &[u32] = &[103623, 106271, 103915, 104121, 105992];
pub const AMMO_PLUS_50_IDS: &[u32] = &[
    103914, 104120, 105991, 106270, 202180, 103623, 106271, 103951, 103952, 103953, 103860,
    103543, 103544, 103787, 103809, 103811, 105536, 105548, 106256, 106293, 106332,
];

pub fn is_glacier_item(id: u32) -> bool {
    GLACIER_WEAPON_IDS.contains(&id)
}

pub fn is_neon_item(id: u32) -> bool {
    NEON_WEAPON_IDS.contains(&id)
}

pub fn is_ammo_plus_50(id: u32) -> bool {
    AMMO_PLUS_50_IDS.contains(&id)
}

pub fn item_class(item_id: u32) -> u32 {
    item_id / 100_000
}

pub fn equip_slot_of(item_id: u32) -> Option<usize> {
    let c = item_class(item_id);
    match c {
        1..=5 => Some((c - 1) as usize),
        6 => Some(8),
        7..=14 => Some((9 + (c - 7)) as usize),
        27 => Some(17),
        _ => None,
    }
}

pub fn is_activatable_equipment(item_id: u32) -> bool {
    let c = item_class(item_id);
    (1..=14).contains(&c) || c == 15 || c == 27 || (30..=35).contains(&c)
}

pub fn use_effect_of(item_id: u32) -> u32 {
    if item_id > 1_700_000 {
        1_600_000 + (item_id % 1000)
    } else {
        item_id
    }
}

pub fn is_interactive_use_item(item_id: u32) -> bool {
    matches!(
        use_effect_of(item_id),
        1600001
            | 1600002
            | 1600003
            | 1600005
            | 1600006
            | 1600009
            | 1600010
            | 1600014
            | 1600047
            | 1600051
            | 1600052
            | 1600085
            | 1600186
            | 1600187
            | 1600205
    )
}

pub fn known_item_name(item_id: u32) -> &'static str {
    match item_id {
        // Primary Weapons & Glacier / Neon / Special
        103001 => "K-2",
        103004 => "SG-550",
        103005 => "AK-47 Ext.",
        103006 => "M4A1 Ext.",
        103010 => "AUG A3",
        103013 => "G36C Ext.",
        103025 => "AK SOPMOD",
        103051 => "AUG A3 Gold",
        103063 => "SC-2010",
        103088 => "AUG A3 GRS",
        103099 => "P90 Ext. GRS",
        103274 => "AUG A3 Demonic",
        103336 => "AUG A3 Samurai",
        103543 => "AUG A3 EvosGalaxy",
        103544 => "SC-2010 EvosGalaxy",
        103623 => "AUG A3 Cyberpunk Deluxe",
        103787 => "AUG A3 Element of Fire",
        103791 => "SC-2010 PBNC2022",
        103809 => "AUG A3 PBIC2023",
        103811 => "FAMAS G2 Commando PBIC2023",
        103860 => "Pindad SS3 Silver",
        103914 => "AUG A3 Glacier",
        103915 => "AUG A3 Neon Pulse",
        103951 => "Pindad SS3 Silence",
        103952 => "Pindad SS3 Silence Silver",
        103953 => "Pindad SS3 Silence Gold",
        104001 => "MP5K",
        104005 => "Kriss S.V",
        104006 => "P90 Ext.",
        104010 => "OA-93",
        104054 => "Kriss S.V GRS",
        104079 => "OA-93 GRS",
        104120 => "P90 Silence Glacier",
        104121 => "P90 Neon Pulse",
        105001 => "Dragunov",
        105003 => "PSG-1",
        105006 => "Dragunov G.",
        105011 => "L115A1",
        105018 => "Cheytac M200",
        105052 => "Tactilite T2",
        105536 => "Tactilite T2 PBNC2022",
        105548 => "Tactilite T2 PBIC2023",
        105991 => "Kar98k TSR Glacier",
        105992 => "Kar98k TSR Neon",
        106001 => "870MCS",
        106003 => "SPAS-15",
        106026 => "M1887",
        106256 => "M1887 PBIC2023",
        106270 => "M1887 Glacier",
        106271 => "M1887 PBIC2024 Neon",
        106293 => "Zombie Slayer PBNC2025 XV",
        106332 => "Zombie Slayer PBNC2026 XVI",
        100003001 => "K-2",
        100003004 => "SG-550",
        // Secondary
        202001 => "K-5",
        202003 => "Desert Eagle",
        202011 => "Dual D-Eagle",
        202022 => "K-5",
        202025 => "Glock 18",
        202115 => "Glock 18 Samurai",
        202175 => "Glock 18 Shark",
        202180 => "Desert Eagle Glacier",
        // Melee
        301001 => "M-7",
        301004 => "Amok Kukri",
        301017 => "FangBlade",
        301022 => "Mini Axe",
        301397 => "FangBlade PBIC2023",
        301450 => "FangBlade PBNC2025 XV",
        301453 => "FangBlade Mecha",
        301498 => "FangBlade PBNC2026 XVI",
        301499 => "Karambit Glacier",
        // Throw / Special
        407001 => "K-400",
        407004 => "K-413",
        407008 => "C-5",
        508001 => "Smoke Grenade",
        508002 => "FlashBang",
        508003 => "WP Smoke",
        508005 => "Medical Kit",
        // Characters
        601001 => "Acid Pol (Merah)",
        601003 => "Tarantula (Merah)",
        601005 => "Viper Red",
        601007 => "Hide",
        602002 => "Keen Eyes (Biru)",
        602004 => "Leopard (Biru)",
        602006 => "Rica",
        602008 => "Chou",
        // Berets & Headgear
        701001 => "Helm Standar",
        701002 => "Reinforced Helmet",
        801001 => "Topeng Gas",
        2700013 => "Baret PBTN (Quick Change)",
        2700046 => "Baret Skull Gold (Quick Change + Reload)",
        // Coupons & Effects (16xxxxx / 17xxxxx / 18xxxxx)
        1600001 => "Reset Riwayat Pertandingan",
        1600002 => "Reset Skor Kill/Death",
        1600003 => "Reset Kabur (Escape)",
        1600005 => "Ubah Warna Nama Klan",
        1600006 => "Ubah Warna Nickname",
        1600007 => "Respawn Cepat 30%",
        1600008 => "Tambah Peluru 40%",
        1600009 => "Pangkat Samaran (Fake Rank)",
        1600010 => "Nickname Sementara (Fake Nick)",
        1600014 => "Ubah Warna Crosshair",
        1600026 => "Ganti Senjata Cepat (Quick Change)",
        1600027 => "Reload Cepat (Quick Reload)",
        1600028 => "Mega HP 10%",
        1600029 => "Kebal Spawn +1 Detik",
        1600030 => "Rompi Anti Peluru 5%",
        1600031 => "Peluru FMJ (+10% Damage)",
        1600032 => "Peluru Hollow Point (+10% Akurasi)",
        1600033 => "Pelindung Flashbang",
        1600034 => "C-4 Speed Kit",
        1600035 => "Tambah Slot Granat",
        1600036 => "Peluru Hollow Point Plus",
        1600040 => "Mega HP 5%",
        1600044 => "Rompi Anti Peluru 10%",
        1600047 | 1800047 => "Ganti Nickname Permanen",
        1600051 | 1800051 => "Ganti Nama Klan",
        1600052 | 1800052 => "Ganti Emblem / Lambang Klan",
        1600064 => "Respawn Cepat 50%",
        1600065 => "Rompi Defense 90% (GM)",
        1600077 => "Respawn Cepat 20%",
        1600078 => "Peluru JackHollow (+10% Dmg & Akurasi)",
        1600079 => "Rompi Anti Peluru 20%",
        1600080 => "Instant Respawn 100%",
        1600085 | 1800085 => "PB Inspector",
        1600101 => "Mega HP 10% Spesial",
        1600163 => "Respawn Cepat 30%",
        1600164 => "Respawn Cepat 20%",
        1600165 => "Ganti Senjata Cepat",
        1600166 => "Reload Cepat",
        1600167 => "Kebal Spawn +1 Detik",
        1600169 => "Peluru Hollow Point",
        1600170 => "Peluru FMJ",
        1600182 => "Instant Respawn 100%",
        1600183 => "Respawn Cepat 50%",
        1600185 => "Tambah Peluru 10%",
        1600186 => "Event Fake Nickname",
        1600187 => "Warna Kilatan Muzzle Flash",
        1600191 => "Tambah Lempar Spesial",
        1600205 => "Warna Garis Pinggir Nickname",
        1600211 => "Tambah Lempar Spesial Plus",
        _ => "",
    }
}

pub fn item_display_name(item_id: u32) -> String {
    let direct = known_item_name(item_id);
    if !direct.is_empty() {
        return direct.to_string();
    }
    if item_class(item_id) == 17 {
        let days = (item_id % 100_000) / 1000;
        let eff = 1_600_000 + (item_id % 1000);
        let base = known_item_name(eff);
        if !base.is_empty() {
            return if days > 0 {
                format!("{base} ({days} Hari)")
            } else {
                base.to_string()
            };
        }
    }
    let c = item_class(item_id);
    let prefix = match c {
        1 => "Senjata Utama",
        2 => "Pistol",
        3 => "Senjata Jarak Dekat",
        4 => "Granat",
        5 => "Item Spesial",
        6 => "Karakter",
        7 => "Pelindung Kepala",
        8 => "Topeng",
        9..=14 => "Aksesori Karakter",
        16 => "Item Maintenance",
        17 => "Kupon Efek",
        18 => "Kupon Khusus",
        27 => "Baret",
        28 => "Kotak Hadiah",
        _ => "Item",
    };
    format!("{prefix} #{item_id}")
}

pub fn item_description(item_id: u32) -> String {
    if is_glacier_item(item_id) {
        return "Edisi terbatas Seri Glacier dengan efek es kristal & +50% kapasitas peluru."
            .to_string();
    }
    if is_neon_item(item_id) {
        return "Edisi terbatas Seri Neon dengan aksen cahaya siber & +50% kapasitas peluru."
            .to_string();
    }
    if is_ammo_plus_50(item_id) {
        return "Senjata premium dengan peningkatan +50% kapasitas peluru magasin dan cadangan."
            .to_string();
    }
    match use_effect_of(item_id) {
        1600047 => "Mengubah nickname akun secara permanen (cek ketersediaan sebelum simpan).",
        1600051 => "Mengubah nama klan (khusus Ketua Klan).",
        1600052 => "Mengubah emblem 2-lapis klan (Latar + Ikon + Warna).",
        1600009 => "Menampilkan pangkat samaran di lobby dan room.",
        1600010 | 1600186 => "Menggunakan nickname sementara di lobby dan pertandingan.",
        1600006 => "Mengubah warna tampilan nickname kamu.",
        1600014 => "Mengubah warna garis crosshair di dalam pertandingan.",
        1600205 => "Mengubah warna border kartu nama nickname.",
        1600187 => "Mengubah warna efek kilatan tembakan (muzzle flash).",
        1600005 => "Mengubah warna nama klan (khusus Ketua Klan).",
        1600001 => "Mereset total riwayat menang/kalah/pertandingan.",
        1600002 => "Mereset statistik Kill/Death kembali ke 0.",
        1600003 => "Mereset jumlah kabur (escape) di profil.",
        1600085 => "Melihat perlengkapan lengkap pemain lain di dalam Ready Room.",
        _ => "Perlengkapan tempur resmi PB Neon.",
    }
    .to_string()
}

#[derive(Debug, Clone, Copy)]
pub struct TitleDef {
    pub id: u8,
    pub set_idx: u8,
    pub name: &'static str,
    pub plus_desc: &'static str,
    pub minus_desc: &'static str,
    pub ribbon: u32,
    pub ensign: u32,
    pub medal: u32,
    pub master: u32,
    pub req_rank: u32,
    pub req1: u8,
    pub req2: u8,
    pub class_id: u8,
}

pub const TITLES_44: [TitleDef; 44] = [
    TitleDef { id: 1, set_idx: 1, name: "Junior Trooper", plus_desc: "Tinggi Lompatan +1", minus_desc: "-", ribbon: 1, ensign: 0, medal: 0, master: 0, req_rank: 1, req1: 0, req2: 0, class_id: 1 },
    TitleDef { id: 2, set_idx: 2, name: "Senior Trooper", plus_desc: "Kelincahan +1", minus_desc: "-", ribbon: 2, ensign: 0, medal: 0, master: 0, req_rank: 2, req1: 1, req2: 0, class_id: 1 },
    TitleDef { id: 3, set_idx: 3, name: "Veteran Trooper", plus_desc: "Lompatan +2, Kurangi Jatuh +1", minus_desc: "-", ribbon: 3, ensign: 0, medal: 0, master: 0, req_rank: 3, req1: 2, req2: 0, class_id: 1 },
    TitleDef { id: 4, set_idx: 4, name: "Elite Trooper", plus_desc: "Kelincahan +2, Kurangi Jatuh +1", minus_desc: "-", ribbon: 4, ensign: 0, medal: 0, master: 0, req_rank: 4, req1: 3, req2: 0, class_id: 1 },
    TitleDef { id: 5, set_idx: 5, name: "Junior Assault", plus_desc: "Kontrol Recoil +1, Buka Slot Gelar 2", minus_desc: "DPD Rate -1", ribbon: 0, ensign: 2, medal: 0, master: 1, req_rank: 5, req1: 4, req2: 0, class_id: 2 },
    TitleDef { id: 6, set_idx: 6, name: "Junior Recon", plus_desc: "DPD Rate +1, Buka Slot Gelar 2", minus_desc: "Kecepatan Tembak -1", ribbon: 0, ensign: 2, medal: 0, master: 2, req_rank: 5, req1: 4, req2: 0, class_id: 4 },
    TitleDef { id: 7, set_idx: 7, name: "Junior Support", plus_desc: "Kecepatan Tembak +1, Buka Slot Gelar 2", minus_desc: "Kontrol Recoil -1", ribbon: 0, ensign: 2, medal: 0, master: 1, req_rank: 5, req1: 4, req2: 0, class_id: 6 },
    TitleDef { id: 8, set_idx: 8, name: "Assaulter", plus_desc: "Kontrol Recoil +1, Buka Senjata Assault", minus_desc: "-", ribbon: 0, ensign: 3, medal: 0, master: 1, req_rank: 8, req1: 5, req2: 0, class_id: 2 },
    TitleDef { id: 9, set_idx: 15, name: "Veteran Assaulter", plus_desc: "Kontrol Recoil +2", minus_desc: "DPD Rate -2", ribbon: 0, ensign: 0, medal: 6, master: 2, req_rank: 12, req1: 8, req2: 0, class_id: 2 },
    TitleDef { id: 10, set_idx: 22, name: "Senior Assaulter", plus_desc: "Kontrol Recoil +2, Buka G36C Ext.", minus_desc: "DPD Rate -1", ribbon: 0, ensign: 0, medal: 14, master: 4, req_rank: 17, req1: 9, req2: 0, class_id: 2 },
    TitleDef { id: 11, set_idx: 29, name: "Storm Assaulter", plus_desc: "Kontrol Recoil +3, Buka Slot Gelar 3", minus_desc: "DPD Rate -3", ribbon: 0, ensign: 0, medal: 13, master: 3, req_rank: 21, req1: 10, req2: 28, class_id: 2 },
    TitleDef { id: 12, set_idx: 33, name: "Assault Commander", plus_desc: "Kontrol Recoil +3, Buka AUG A3", minus_desc: "DPD Rate -2", ribbon: 0, ensign: 0, medal: 21, master: 6, req_rank: 26, req1: 11, req2: 0, class_id: 2 },
    TitleDef { id: 13, set_idx: 39, name: "Assault Master", plus_desc: "Kontrol Recoil +4, Buka Baret Merah", minus_desc: "DPD Rate -4", ribbon: 0, ensign: 0, medal: 26, master: 7, req_rank: 31, req1: 11, req2: 0, class_id: 2 },
    TitleDef { id: 14, set_idx: 10, name: "Sniper Scout", plus_desc: "DPD Rate +1, Buka Dragunov G.", minus_desc: "-", ribbon: 0, ensign: 9, medal: 0, master: 4, req_rank: 8, req1: 6, req2: 0, class_id: 4 },
    TitleDef { id: 15, set_idx: 17, name: "Veteran Sniper", plus_desc: "DPD Rate +2", minus_desc: "Kecepatan Tembak -2", ribbon: 0, ensign: 8, medal: 0, master: 2, req_rank: 12, req1: 14, req2: 0, class_id: 4 },
    TitleDef { id: 16, set_idx: 24, name: "Senior Sniper", plus_desc: "DPD Rate +2, Buka PSG-1 S.", minus_desc: "Kecepatan Tembak -1", ribbon: 0, ensign: 0, medal: 14, master: 4, req_rank: 17, req1: 15, req2: 0, class_id: 4 },
    TitleDef { id: 17, set_idx: 30, name: "Shadow Sniper", plus_desc: "DPD Rate +3, Buka Slot Gelar 3", minus_desc: "Kecepatan Tembak -3", ribbon: 0, ensign: 0, medal: 13, master: 3, req_rank: 21, req1: 16, req2: 32, class_id: 4 },
    TitleDef { id: 18, set_idx: 35, name: "Sniper Commander", plus_desc: "DPD Rate +3, Buka L115A1", minus_desc: "Kecepatan Tembak -2", ribbon: 0, ensign: 0, medal: 21, master: 6, req_rank: 26, req1: 17, req2: 0, class_id: 4 },
    TitleDef { id: 19, set_idx: 40, name: "Sniper Master", plus_desc: "DPD Rate +4, Buka Baret Kuning", minus_desc: "Kecepatan Tembak -4", ribbon: 0, ensign: 0, medal: 26, master: 3, req_rank: 31, req1: 18, req2: 0, class_id: 4 },
    TitleDef { id: 20, set_idx: 12, name: "Submachine Gunner", plus_desc: "Kecepatan Tembak +1, Buka MP5K", minus_desc: "-", ribbon: 0, ensign: 6, medal: 0, master: 1, req_rank: 8, req1: 7, req2: 0, class_id: 6 },
    TitleDef { id: 21, set_idx: 19, name: "Veteran SMG", plus_desc: "Kecepatan Tembak +2", minus_desc: "Kontrol Recoil -2", ribbon: 0, ensign: 0, medal: 20, master: 2, req_rank: 12, req1: 20, req2: 0, class_id: 6 },
    TitleDef { id: 22, set_idx: 26, name: "Senior SMG", plus_desc: "Kecepatan Tembak +2, Buka P90 Ext.", minus_desc: "Kontrol Recoil -1", ribbon: 0, ensign: 0, medal: 20, master: 4, req_rank: 17, req1: 21, req2: 0, class_id: 6 },
    TitleDef { id: 23, set_idx: 31, name: "Rapid SMG", plus_desc: "Kecepatan Tembak +3, Buka Slot Gelar 3", minus_desc: "Kontrol Recoil -3", ribbon: 0, ensign: 13, medal: 23, master: 21, req_rank: 21, req1: 22, req2: 42, class_id: 6 },
    TitleDef { id: 24, set_idx: 37, name: "SMG Commander", plus_desc: "Kecepatan Tembak +3, Buka Kriss S.V", minus_desc: "Kontrol Recoil -2", ribbon: 0, ensign: 0, medal: 28, master: 6, req_rank: 26, req1: 23, req2: 0, class_id: 6 },
    TitleDef { id: 25, set_idx: 42, name: "SMG Master", plus_desc: "Kecepatan Tembak +4, Buka Baret Hitam", minus_desc: "Kontrol Recoil -4", ribbon: 0, ensign: 0, medal: 28, master: 7, req_rank: 31, req1: 24, req2: 0, class_id: 6 },
    TitleDef { id: 26, set_idx: 9, name: "Melee Striker", plus_desc: "Kecepatan Gerak +1, Buka Dual Knife", minus_desc: "Tembakan Pertama -1", ribbon: 0, ensign: 6, medal: 1, master: 0, req_rank: 8, req1: 5, req2: 0, class_id: 3 },
    TitleDef { id: 27, set_idx: 16, name: "Veteran Striker", plus_desc: "Kecepatan Gerak +1", minus_desc: "-", ribbon: 0, ensign: 0, medal: 6, master: 0, req_rank: 12, req1: 26, req2: 0, class_id: 3 },
    TitleDef { id: 28, set_idx: 23, name: "Senior Striker", plus_desc: "Kecepatan Gerak +2, Buka Amok Kukri", minus_desc: "Tembakan Pertama -2", ribbon: 0, ensign: 3, medal: 14, master: 0, req_rank: 17, req1: 27, req2: 0, class_id: 3 },
    TitleDef { id: 29, set_idx: 34, name: "Blade Master", plus_desc: "Kecepatan Gerak +2, Buka Mini Axe", minus_desc: "-", ribbon: 0, ensign: 0, medal: 12, master: 6, req_rank: 31, req1: 28, req2: 0, class_id: 3 },
    TitleDef { id: 30, set_idx: 11, name: "Pistol Shooter", plus_desc: "Akurasi +1, Buka Dual Handgun", minus_desc: "Kecepatan Gerak -1", ribbon: 0, ensign: 9, medal: 0, master: 1, req_rank: 8, req1: 6, req2: 0, class_id: 5 },
    TitleDef { id: 31, set_idx: 18, name: "Veteran Shooter", plus_desc: "Akurasi +1, Buka P99 & HAK", minus_desc: "-", ribbon: 0, ensign: 0, medal: 6, master: 2, req_rank: 12, req1: 30, req2: 0, class_id: 5 },
    TitleDef { id: 32, set_idx: 25, name: "Senior Shooter", plus_desc: "Akurasi +2, Buka Dual D-Eagle", minus_desc: "Kecepatan Gerak -2", ribbon: 0, ensign: 0, medal: 14, master: 3, req_rank: 17, req1: 31, req2: 0, class_id: 5 },
    TitleDef { id: 33, set_idx: 36, name: "Gunfighter", plus_desc: "Akurasi +2, Buka Glock 18", minus_desc: "Kecepatan Gerak -1", ribbon: 0, ensign: 0, medal: 12, master: 4, req_rank: 26, req1: 32, req2: 0, class_id: 5 },
    TitleDef { id: 34, set_idx: 41, name: "Pistol Master", plus_desc: "Akurasi +3, Buka Baret Pistol", minus_desc: "Kecepatan Gerak -3", ribbon: 0, ensign: 0, medal: 14, master: 6, req_rank: 31, req1: 33, req2: 0, class_id: 5 },
    TitleDef { id: 35, set_idx: 13, name: "Shotgun Breacher", plus_desc: "Tembakan Pertama +1, Buka 870MCS W.", minus_desc: "Akurasi -1", ribbon: 0, ensign: 6, medal: 0, master: 1, req_rank: 8, req1: 7, req2: 0, class_id: 8 },
    TitleDef { id: 36, set_idx: 20, name: "Veteran Breacher", plus_desc: "Tembakan Pertama +1", minus_desc: "-", ribbon: 0, ensign: 0, medal: 8, master: 2, req_rank: 12, req1: 35, req2: 0, class_id: 8 },
    TitleDef { id: 37, set_idx: 27, name: "Senior Breacher", plus_desc: "Tembakan Pertama +2, Buka SPAS-15", minus_desc: "Akurasi -2", ribbon: 0, ensign: 10, medal: 0, master: 4, req_rank: 17, req1: 36, req2: 0, class_id: 8 },
    TitleDef { id: 38, set_idx: 38, name: "Heavy Breacher", plus_desc: "Tembakan Pertama +2, Buka M1887 W.", minus_desc: "Akurasi -1", ribbon: 0, ensign: 13, medal: 0, master: 5, req_rank: 26, req1: 37, req2: 0, class_id: 8 },
    TitleDef { id: 39, set_idx: 43, name: "Shotgun Master", plus_desc: "Tembakan Pertama +3, Buka Baret Hijau", minus_desc: "Akurasi -3", ribbon: 0, ensign: 0, medal: 15, master: 6, req_rank: 31, req1: 38, req2: 0, class_id: 8 },
    TitleDef { id: 40, set_idx: 14, name: "Grenadier", plus_desc: "Kecepatan Lempar +1, Buka WP Smoke", minus_desc: "-", ribbon: 0, ensign: 0, medal: 6, master: 1, req_rank: 8, req1: 7, req2: 0, class_id: 7 },
    TitleDef { id: 41, set_idx: 21, name: "Veteran Grenadier", plus_desc: "Waktu Ledak Bom -1", minus_desc: "-", ribbon: 0, ensign: 0, medal: 7, master: 2, req_rank: 12, req1: 40, req2: 0, class_id: 7 },
    TitleDef { id: 42, set_idx: 28, name: "Senior Grenadier", plus_desc: "Radius Ledak +1, Buka C-5", minus_desc: "-", ribbon: 0, ensign: 20, medal: 0, master: 3, req_rank: 17, req1: 41, req2: 0, class_id: 7 },
    TitleDef { id: 43, set_idx: 32, name: "Bomb Specialist", plus_desc: "Lempar +1, Radius +1, Slot Gelar 3", minus_desc: "-", ribbon: 0, ensign: 12, medal: 0, master: 5, req_rank: 21, req1: 42, req2: 0, class_id: 7 },
    TitleDef { id: 44, set_idx: 44, name: "Explosion Master", plus_desc: "Waktu Ledak -1, Radius +1, Hadiah Spesial", minus_desc: "-", ribbon: 0, ensign: 0, medal: 15, master: 6, req_rank: 31, req1: 43, req2: 0, class_id: 7 },
];

pub fn title_def(id: u8) -> Option<&'static TitleDef> {
    if (1..=44).contains(&id) {
        Some(&TITLES_44[(id - 1) as usize])
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MissionCardSetDef {
    pub set_id: u8,
    pub name: &'static str,
    pub price_gold: u32,
    pub min_rank: u32,
    pub category: &'static str,
}

pub const MISSION_CARD_SETS: &[MissionCardSetDef] = &[
    MissionCardSetDef { set_id: 1, name: "Misi Tutorial", price_gold: 0, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 5, name: "Misi Assault", price_gold: 5000, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 6, name: "Misi Support", price_gold: 5000, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 7, name: "Misi Infiltration", price_gold: 5000, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 8, name: "Misi Defense", price_gold: 5000, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 9, name: "Misi Explosion", price_gold: 5000, min_rank: 0, category: "Umum" },
    MissionCardSetDef { set_id: 10, name: "Misi Suppression", price_gold: 10000, min_rank: 5, category: "Umum" },
    MissionCardSetDef { set_id: 11, name: "Misi Special Forces", price_gold: 15000, min_rank: 17, category: "Umum" },
    MissionCardSetDef { set_id: 12, name: "Misi Total", price_gold: 20000, min_rank: 31, category: "Umum" },
    MissionCardSetDef { set_id: 2, name: "Misi Tutorial Dinosaurus", price_gold: 0, min_rank: 0, category: "Khusus" },
    MissionCardSetDef { set_id: 3, name: "Misi Tutorial Survivor", price_gold: 0, min_rank: 0, category: "Khusus" },
    MissionCardSetDef { set_id: 14, name: "Misi Dinosaurus", price_gold: 6000, min_rank: 0, category: "Khusus" },
    MissionCardSetDef { set_id: 15, name: "Misi Survivor", price_gold: 6000, min_rank: 0, category: "Khusus" },
    MissionCardSetDef { set_id: 16, name: "Misi Dinosaurus Lvl 2", price_gold: 9000, min_rank: 5, category: "Khusus" },
    MissionCardSetDef { set_id: 17, name: "Misi Survivor Lvl 2", price_gold: 9000, min_rank: 5, category: "Khusus" },
    MissionCardSetDef { set_id: 13, name: "Misi Event", price_gold: 0, min_rank: 0, category: "Event" },
];

pub fn mission_set_name(set_id: u8) -> &'static str {
    MISSION_CARD_SETS
        .iter()
        .find(|s| s.set_id == set_id)
        .map(|s| s.name)
        .unwrap_or("Kartu Misi")
}

pub fn nickname_color_hex(idx: u8) -> &'static str {
    const HEXES: [&str; 11] = [
        "#F8FAFC", "#791700", "#E36000", "#FFD303", "#C4D500", "#80D900",
        "#20AB00", "#03B5FF", "#0060E3", "#00236B", "#732575",
    ];
    HEXES.get(idx as usize).copied().unwrap_or("#F8FAFC")
}

pub fn nick_border_css(idx: u8) -> &'static str {
    nickname_color_hex(idx)
}

pub fn room_mode_by_parts(rule: u8, stage: u8, room_type: u8) -> &'static RoomModeDef {
    ROOM_MODES
        .iter()
        .find(|m| m.rule == rule && m.stage == stage && m.room_type == room_type)
        .unwrap_or(&ROOM_MODES[0])
}

/**
 * Kumpulan icon on-screen controls (virtual-keymapping.ts).
 *
 * Tiap icon adalah SVG utuh. Cara ganti: timpa seluruh isi `<svg ...>...</svg>` milik icon
 * tersebut (mis. hasil copy dari Lucide / Heroicons / Figma).
 *
 * Catatan style: warna, ketebalan garis, dan ukuran diatur CSS di virtual-keymapping.ts
 * (`.vkm-btn svg`: fill none, stroke currentColor, ukuran 46% tombol). Jadi jangan isi atribut
 * width / height / fill / stroke di tag <svg> kalau ingin tampil seragam. Untuk icon berwarna
 * sendiri, atribut di elemen anak (mis. fill="currentColor" atau fill="#fff") tetap berlaku.
 *
 * Cara tambah icon: tambah entri baru di ICON_SVG lalu pakai `ICON.namaBaru`.
 * Cara ganti icon slot senjata 1-6: ubah SLOT_ICON_NAMES (null = tampilkan angka saja).
 */

export const ICON_SVG = {
  // movement / combat
  jump: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="11.5" cy="5.5" r="2.2" fill="currentColor" stroke="none"/>
      <path d="M11.5 8.5v5.5M11.5 10l4.5-2M11.5 10l-3.5 1.5M11.5 14l-4 5.5M11.5 14l4.5 3"/>
    </svg>`,
  crouch: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="10" cy="7.5" r="2.2" fill="currentColor" stroke="none"/>
      <path d="M10 10.2l-.6 4.8M10 11.2h6.8M9.4 15l4.2 1.4-.6 3.6M9.4 15l-3.4 4"/>
    </svg>`,
  reload: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M20 12a8 8 0 1 1-2.6-5.9M20 4v5h-5"/>
    </svg>`,
  fire: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M5.5 5.5l6.5 2.5 5.5 5.5-4 4-5.5-5.5z" fill="currentColor" stroke="none"/>
      <path d="M15 17l3.5 3.5M18 14l2.5 2.5M14 18l2.5 2.5"/>
    </svg>`,
  aim: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="7.5"/>
      <path d="M12 2.5v4.5M12 17v4.5M2.5 12H7M17 12h4.5"/>
      <circle cx="12" cy="12" r="1.8" fill="#ef4444" stroke="none"/>
    </svg>`,
  walk: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="5" r="2.2" fill="currentColor" stroke="none"/>
      <path d="M12 8v6M12 9.5l3.5 2.5M12 9.5l-3 2.5M12 14l-3 6M12 14l3 6"/>
    </svg>`,
  action: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M9 11V5.5a1.5 1.5 0 0 1 3 0V10M12 9.5a1.5 1.5 0 0 1 3 0V11M15 10.5a1.5 1.5 0 0 1 3 0V15a6 6 0 0 1-6 6h-.5a5.5 5.5 0 0 1-4.6-2.5L4.5 14.5a1.6 1.6 0 0 1 2.6-1.8L9 15"/>
    </svg>`,

  // utility keys
  swap: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M17 4l3 3-3 3M20 7H8a5 5 0 0 0-4.6 3"/>
      <path d="M7 20l-3-3 3-3M4 17h12a5 5 0 0 0 4.6-3"/>
    </svg>`,
  drop: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="6" y="10" width="12" height="7" rx="1.5" fill="currentColor" stroke="none"/>
      <path d="M7.5 10V5.5M10.5 10V4.5M13.5 10V4.5M16.5 10V6"/>
      <path d="M12 17v4M9.5 18.8L12 21.2l2.5-2.4"/>
    </svg>`,
  laser: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="2.2"/>
      <path d="M3 12h5M16 12h5M12 3v5M12 16v5"/>
    </svg>`,
  dualLaser: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="3.5" y="7" width="5.5" height="10" rx="1.4"/>
      <rect x="15" y="7" width="5.5" height="10" rx="1.4"/>
      <circle cx="12" cy="12" r="1.7" fill="currentColor" stroke="none"/>
      <path d="M12 3.5v3.5M12 17v3.5"/>
    </svg>`,
  weaponMenu: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="5.5" y="7" width="13" height="13" rx="2.5" fill="currentColor" stroke="none"/>
      <path d="M9 7V5.2a3 3 0 0 1 6 0V7"/>
      <path d="M8 11.5h8" stroke="#0b1120" stroke-width="2.2"/>
    </svg>`,
  dual: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="3.5" y="7" width="7" height="10" rx="1.5"/>
      <rect x="13.5" y="7" width="7" height="10" rx="1.5"/>
    </svg>`,

  // weapon slots 1-6
  rifle: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M2 12.5h13l2-2h5v3h-6l-1.5 2H10l-1 3.5H6l1-3.5H2z"/>
    </svg>`,
  pistol: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M4 8.5h14.5v4.5H12v6.5H8.5V13H4z"/>
    </svg>`,
  knife: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M4 20L17.5 6.5 20 4l-.5 4.5L13 15l-3 .5L8 18z"/>
    </svg>`,
  grenade: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="14.5" r="6"/>
      <path d="M10 8.5V5h4.5M14.5 5l2.5 1.5"/>
    </svg>`,
  special: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="4" y="7.5" width="16" height="12" rx="2" fill="currentColor" stroke="none"/>
      <path d="M9 7.5V5.5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/>
      <path d="M12 10.5v6M9 13.5h6" stroke="#dc2626" stroke-width="2.6"/>
    </svg>`,

  // radio: tower antenna + waves across Radio 1/2/3
  radioMenu: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="8" r="2" fill="currentColor" stroke="none"/>
      <path d="M12 10l-4.5 10M12 10l4.5 10M9 15.5h6"/>
      <path d="M7.5 4.5a6.5 6.5 0 0 0 0 7M16.5 4.5a6.5 6.5 0 0 1 0 7"/>
    </svg>`,
  radio1: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="8" r="2" fill="currentColor" stroke="none"/>
      <path d="M12 10l-4.5 10M12 10l4.5 10M9 15.5h6"/>
      <path d="M7.5 4.5a6.5 6.5 0 0 0 0 7M16.5 4.5a6.5 6.5 0 0 1 0 7"/>
    </svg>`,
  radio2: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="8" r="2" fill="currentColor" stroke="none"/>
      <path d="M12 10l-4.5 10M12 10l4.5 10M9 15.5h6"/>
      <path d="M7.5 4.5a6.5 6.5 0 0 0 0 7M16.5 4.5a6.5 6.5 0 0 1 0 7"/>
    </svg>`,
  radio3: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="8" r="2" fill="currentColor" stroke="none"/>
      <path d="M12 10l-4.5 10M12 10l4.5 10M9 15.5h6"/>
      <path d="M7.5 4.5a6.5 6.5 0 0 0 0 7M16.5 4.5a6.5 6.5 0 0 1 0 7"/>
    </svg>`,

  // interface
  menu: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="3.2"/>
      <path d="M12 2.5v2.5M12 19v2.5M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M2.5 12H5M19 12h2.5M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8"/>
    </svg>`,
  score: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="4.5" y="11" width="3.8" height="8.5" rx=".8" fill="currentColor" stroke="none"/>
      <rect x="10.1" y="5" width="3.8" height="14.5" rx=".8" fill="currentColor" stroke="none"/>
      <rect x="15.7" y="8" width="3.8" height="11.5" rx=".8" fill="currentColor" stroke="none"/>
    </svg>`,
  chat: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M4 5.5h16V15.5H9.5L5.5 19V15.5H4z" fill="currentColor" stroke="none"/>
      <circle cx="8.5" cy="10.5" r="1.2" fill="#0b1120" stroke="none"/>
      <circle cx="12" cy="10.5" r="1.2" fill="#0b1120" stroke="none"/>
      <circle cx="15.5" cy="10.5" r="1.2" fill="#0b1120" stroke="none"/>
    </svg>`,
  send: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M21 3L10.5 13.5M21 3l-6.5 18-4-7.5L3 9.5z"/>
    </svg>`,
  mic: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <rect x="9" y="2.5" width="6" height="11" rx="3"/>
      <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3.5M8.5 21.5h7"/>
    </svg>`,
  micOff: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M9 5.5a3 3 0 0 1 6 0v5M5.5 11.5a6.5 6.5 0 0 0 10.6 5M12 18v3.5M8.5 21.5h7M3 3l18 18"/>
    </svg>`,
  speakerOn: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M11 5L6 9H3v6h3l5 4V5z"/>
      <path d="M15.5 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12"/>
    </svg>`,
  speakerOff: `
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
      <path d="M11 5L6 9H3v6h3l5 4V5z"/>
      <path d="M21 9l-5 6M16 9l5 6"/>
    </svg>`,
} as const;

export type IconName = keyof typeof ICON_SVG;

/** Siap pakai: ICON.fire, ICON.dual, ... (SVG yang sama, tanpa spasi / baris kosong di sekitarnya). */
export const ICON = Object.fromEntries(
  Object.entries(ICON_SVG).map(([name, svg]) => [name, svg.trim().replace(/>\s+</g, "><")]),
) as Record<IconName, string>;

/** Icon tombol senjata slot 1-6. null = tampilkan nomor slot saja. */
export const SLOT_ICON_NAMES: Array<IconName | null> = [
  "rifle",
  "pistol",
  "knife",
  "grenade",
  "special",
  null,
];

/** Icon tombol radio 1-3 (Z / X / C). */
export const RADIO_ICONS: string[] = [ICON.radio1, ICON.radio2, ICON.radio3];

export const SLOT_ICONS: string[] = SLOT_ICON_NAMES.map((name) => (name ? ICON[name] : ""));
import { createHash } from "node:crypto";
import { mkdir, open, readdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import path from "node:path";

const [assets, target] = process.argv.slice(2);
if (!assets || !target) throw new Error("Usage: buildAssetPacks.mjs ASSETS OUTPUT");
await mkdir(target, { recursive: true });
const LIMIT = 64 * 1024 * 1024;

const POPULAR_MAPS = new Set([
  "nstation",
  "crackdown",
  "luxville",
  "downtown",
  "redrock",
  "burninghall",
  "library",
  "midtown",
]);

const CORE_UI_SUBDIRS = new Set(["atlas", "clanmark", "cross-hud", "fonts", "scenes", "strings"]);
const CORE_WEAPON_SUBDIRS = new Set(["anim", "fx", "sfx"]);

const PACK_META = [
  {
    id: "core",
    name: "Paket Utama (Minimalis)",
    description: "Wajib untuk main lancar: HUD, efek suara tembakan, animasi senjata, objek arena & konfigurasi inti.",
    recommended: true,
  },
  {
    id: "maps-popular",
    name: "Map Populer (Map Favorit)",
    description: "M. Station, Crackdown, Luxville, Downtown, Red Rock, Burning Hall, Library & Midtown.",
    recommended: true,
  },
  {
    id: "ui-full",
    name: "Ikon & Grafis UI Lengkap",
    description: "Wajib agar Toko & Inventaris mulus: seluruh ikon senjata, karakter, banner, dan grafis lobi.",
    recommended: true,
  },
  {
    id: "chars-equip",
    name: "Karakter & Perlengkapan",
    description: "Semua model 3D karakter Tim Merah/Biru, helm, topeng, dan baret.",
    recommended: false,
  },
  {
    id: "maps-extra",
    name: "Map Tambahan (Semua Map Lainnya)",
    description: "Seluruh 50+ map tambahan lainnya agar loading arena instan tanpa unduh ulang.",
    recommended: false,
  },
  {
    id: "weapons-models",
    name: "Model 3D Semua Senjata (Lengkap)",
    description: "Koleksi lengkap model 3D 700+ senjata & skin (ukuran besar, disarankan pakai Wi-Fi).",
    recommended: false,
  },
];

function classifyAsset(relative) {
  const parts = relative.split("/");
  const top = parts[0] || "";
  const sub = parts[1] || "";

  if (top === "config" || top === "cross" || top === "loading-neon" || top === "sfx" || top === "objects") {
    return "core";
  }
  if (top === "ui") {
    if (parts.length === 2 || CORE_UI_SUBDIRS.has(sub)) return "core";
    return "ui-full";
  }
  if (top === "weapons") {
    if (parts.length === 2 || CORE_WEAPON_SUBDIRS.has(sub)) return "core";
    return "weapons-models";
  }
  if (top === "chars") {
    if (parts.length === 2) return "core";
    return "chars-equip";
  }
  if (top === "equip") {
    return "chars-equip";
  }
  if (top === "maps") {
    if (parts.length === 2) return "core";
    if (POPULAR_MAPS.has(sub.toLowerCase())) return "maps-popular";
    return "maps-extra";
  }
  return "core";
}

async function* walkFiles(dir = "") {
  const entries = await readdir(path.join(assets, dir), { withFileTypes: true });
  const names = new Set(entries.map((e) => e.name.toLowerCase()));
  for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name, "en"))) {
    const relative = dir ? path.posix.join(dir, entry.name) : entry.name;
    if (entry.isDirectory()) yield* walkFiles(relative);
    else if (entry.isFile()) {
      const lower = entry.name.toLowerCase();
      if (lower.endsWith(".wav") && names.has(lower.replace(/\.wav$/, ".ogg"))) continue;
      if (lower.endsWith(".dds") && lower !== "env_ref.dds" && names.has(lower.replace(/\.dds$/, ".ktx2"))) continue;
      yield [relative, (await stat(path.join(assets, relative))).size];
    }
  }
}

const grouped = new Map(PACK_META.map((p) => [p.id, []]));
for await (const entry of walkFiles()) {
  const packId = classifyAsset(entry[0]);
  grouped.get(packId).push(entry);
}

async function buildPack(meta, entries) {
  const chunks = [];
  let group = [];
  let bytes = 0;

  async function flush() {
    if (!group.length) return;
    const header = Buffer.from(JSON.stringify(group));
    const prefix = Buffer.alloc(4);
    prefix.writeUInt32LE(header.length);
    const hash = createHash("sha256");
    const tmp = path.join(target, `${meta.id}.block.next`);
    const output = await open(tmp, "w");
    let size = 0;
    async function write(data) {
      hash.update(data);
      await output.writeFile(data);
      size += data.length;
    }
    try {
      await write(prefix);
      await write(header);
      for (const [relative, expected] of group) {
        const data = await readFile(path.join(assets, relative));
        if (data.length !== expected) throw new Error(`Asset changed while packaging: ${relative}`);
        await write(data);
      }
    } finally {
      await output.close();
    }
    const file = `${meta.id}-${hash.digest("hex").slice(0, 24)}.pbpack`;
    await rename(tmp, path.join(target, file));
    chunks.push({ file, bytes, transferBytes: size, count: group.length });
    group = [];
    bytes = 0;
  }

  for (const entry of entries) {
    if (group.length && bytes + entry[1] > LIMIT) await flush();
    group.push(entry);
    bytes += entry[1];
  }
  await flush();

  const packBytes = chunks.reduce((n, c) => n + c.bytes, 0);
  const packCount = chunks.reduce((n, c) => n + c.count, 0);
  const version = createHash("sha256")
    .update(chunks.map((c) => c.file).join("\n") || meta.id)
    .digest("hex")
    .slice(0, 24);

  return {
    id: meta.id,
    name: meta.name,
    description: meta.description,
    recommended: meta.recommended,
    version,
    bytes: packBytes,
    count: packCount,
    chunks,
  };
}

const packs = [];
for (const meta of PACK_META) {
  const list = grouped.get(meta.id) ?? [];
  if (!list.length) continue;
  packs.push(await buildPack(meta, list));
}
if (!packs.length) throw new Error("No assets found");

const version = createHash("sha256")
  .update(packs.map((p) => `${p.id}:${p.version}`).join("\n"))
  .digest("hex")
  .slice(0, 24);

const manifest = {
  format: 2,
  version,
  bytes: packs.reduce((n, p) => n + p.bytes, 0),
  count: packs.reduce((n, p) => n + p.count, 0),
  packs,
};

await writeFile(path.join(target, "index.next.json"), JSON.stringify(manifest));
await rename(path.join(target, "index.next.json"), path.join(target, "index.json"));

// Clean up stale/old .pbpack files (e.g., legacy monolithic assets-*.pbpack)
const activeFiles = new Set(["index.json"]);
for (const p of packs) {
  for (const c of p.chunks) activeFiles.add(c.file);
}
for (const entry of await readdir(target, { withFileTypes: true })) {
  if (entry.isFile() && !activeFiles.has(entry.name) && (entry.name.endsWith(".pbpack") || entry.name.endsWith(".next"))) {
    await rm(path.join(target, entry.name), { force: true });
  }
}

console.log(
  JSON.stringify({
    format: manifest.format,
    version,
    files: manifest.count,
    bytes: manifest.bytes,
    packs: packs.map((p) => ({ id: p.id, bytes: p.bytes, count: p.count, chunks: p.chunks.length })),
  }),
);

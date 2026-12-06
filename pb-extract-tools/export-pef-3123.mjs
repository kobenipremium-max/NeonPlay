#!/usr/bin/env node
// Extract all Config/*.pef tables from PB Sea v3.123 Pack/Script.i3Pack -> extracted/pef-br3123/
import fs from 'node:fs';
import path from 'node:path';
import { parsePack, decodeContent } from './i3pack/unpack.mjs';
import { parsePef, resolveNation } from './pef/extract-config.mjs';
import { extractedPath } from './lib/paths.mjs';

const CLIENT_ROOT = process.env.PB_CLIENT_BR3123 || 'E:/Private Server/PB Sea v3.123';
const SCRIPT_PACK = path.join(CLIENT_ROOT, 'Pack', 'Script.i3Pack');
const OUT_DIR = extractedPath('pef-br3123');
// SEAsia / Indonesia locale slot (Nation.nlf: 3 Indonesia, 11 English)
const NATION = Number(process.env.PB_NATION ?? 3);

function main() {
  const buf = fs.readFileSync(SCRIPT_PACK);
  const pack = parsePack(buf);
  const files = pack.nodes.flatMap((n) => n.files || []).filter((f) => /\.pef$/i.test(f.name));
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const summary = [];
  for (const f of files) {
    const raw = buf.subarray(f.offset, f.offset + f.size);
    const dec = (f.attr & 0x08000000) ? decodeContent(raw, f.attr) : raw;
    if (!dec) {
      console.error(`WARN: failed to decode ${f.name}`);
      continue;
    }
    const tree = parsePef(dec);
    const resolved = resolveNation(tree.RegistryRoot ?? tree, NATION);
    const base = f.name.replace(/\.pef$/i, '');
    fs.writeFileSync(path.join(OUT_DIR, `${base}.json`), JSON.stringify(resolved));
    const rootKeys = Object.keys(resolved);
    summary.push({ name: base, rootKeys });
  }
  console.log(`Extracted ${summary.length} PEF tables from PB Sea v3.123 -> ${OUT_DIR}`);
  for (const s of summary) console.log(` - ${s.name}: ${s.rootKeys.join(', ')}`);
}

main();

#!/usr/bin/env node
import { createHash, createHmac } from "node:crypto";
import { createReadStream } from "node:fs";
import { mkdir, readdir, readFile, stat, writeFile } from "node:fs/promises";
import { dirname, join, posix, relative, resolve } from "node:path";

const MIME_TYPES = {
  ".bin": "application/octet-stream",
  ".css": "text/css; charset=utf-8",
  ".cur": "image/x-icon",
  ".dds": "application/octet-stream",
  ".gif": "image/gif",
  ".glb": "model/gltf-binary",
  ".gltf": "model/gltf+json",
  ".htm": "text/html; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".ico": "image/x-icon",
  ".jpeg": "image/jpeg",
  ".jpg": "image/jpeg",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".ktx2": "image/ktx2",
  ".mjs": "text/javascript; charset=utf-8",
  ".mp3": "audio/mpeg",
  ".ogg": "audio/ogg",
  ".otf": "font/otf",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".ttf": "font/ttf",
  ".txt": "text/plain; charset=utf-8",
  ".wasm": "application/wasm",
  ".wav": "audio/wav",
  ".webp": "image/webp",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".xml": "application/xml; charset=utf-8",
};

function parseArgs(argv) {
  const opts = {
    src: "",
    out: "asset-map.json",
    dryRun: false,
    direct: false,
    concurrency: 16,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--src") {
      opts.src = argv[++i] ?? "";
    } else if (a === "--out") {
      opts.out = argv[++i] ?? "asset-map.json";
    } else if (a === "--dry-run") {
      opts.dryRun = true;
    } else if (a === "--direct") {
      opts.direct = true;
    } else if (a === "--concurrency") {
      const n = Number.parseInt(argv[++i] ?? "", 10);
      if (!Number.isFinite(n) || n < 1) {
        throw new Error(`Invalid --concurrency value: ${argv[i]}`);
      }
      opts.concurrency = n;
    } else if (a === "--help" || a === "-h") {
      console.log(
        "Usage: node publish-r2.mjs --src <assets-dir> [--out asset-map.json] [--concurrency 16] [--dry-run] [--direct]"
      );
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${a}`);
    }
  }
  if (!opts.src) {
    throw new Error("Missing required flag: --src <assets-dir>");
  }
  return opts;
}

function contentTypeFor(filename) {
  const dot = filename.lastIndexOf(".");
  if (dot <= 0) return "application/octet-stream";
  const ext = filename.slice(dot).toLowerCase();
  return MIME_TYPES[ext] ?? "application/octet-stream";
}

function publishedPath(dir, name, hash8) {
  const e = name.lastIndexOf(".");
  return e > 0
    ? `${dir}/${name.slice(0, e)}.${hash8}${name.slice(e)}`
    : `${dir}/${name}.${hash8}`;
}

async function walkFiles(rootDir) {
  const files = [];
  const stack = [rootDir];
  while (stack.length > 0) {
    const cur = stack.pop();
    const entries = await readdir(cur, { withFileTypes: true });
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      const full = join(cur, entry.name);
      if (entry.isDirectory()) {
        stack.push(full);
      } else if (entry.isFile()) {
        files.push(full);
      }
    }
  }
  files.sort((a, b) => a.localeCompare(b));
  return files;
}

function sha256File(filePath) {
  return new Promise((res, rej) => {
    const hash = createHash("sha256");
    const stream = createReadStream(filePath);
    stream.on("data", (chunk) => hash.update(chunk));
    stream.on("error", rej);
    stream.on("end", () => res(hash.digest("hex")));
  });
}

function sha256Hex(data) {
  return createHash("sha256").update(data).digest("hex");
}

function hmac(key, data) {
  return createHmac("sha256", key).update(data).digest();
}

function encodeRfc3986Segment(seg) {
  return encodeURIComponent(seg).replace(
    /[!'()*]/g,
    (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`
  );
}

function encodeObjectKey(key) {
  return key.split("/").map(encodeRfc3986Segment).join("/");
}

function formatAmzDate(date) {
  const iso = date.toISOString().replace(/[:-]|\.\d{3}/g, "");
  return {
    amzDate: iso,
    dateStamp: iso.slice(0, 8),
  };
}

class R2Client {
  constructor({ endpoint, bucket, accessKeyId, secretAccessKey }) {
    this.endpointUrl = new URL(endpoint.replace(/\/+$/, ""));
    this.bucket = bucket;
    this.accessKeyId = accessKeyId;
    this.secretAccessKey = secretAccessKey;
    this.region = "auto";
    this.service = "s3";
  }

  buildObjectUrl(key) {
    const basePath = this.endpointUrl.pathname.replace(/\/+$/, "");
    const encodedKey = encodeObjectKey(key);
    const fullPath = `${basePath}/${encodeRfc3986Segment(this.bucket)}/${encodedKey}`;
    return new URL(fullPath, this.endpointUrl.origin);
  }

  signHeaders({ method, url, payloadHash, extraHeaders = {} }) {
    const { amzDate, dateStamp } = formatAmzDate(new Date());
    const headers = {
      host: url.host,
      "x-amz-content-sha256": payloadHash,
      "x-amz-date": amzDate,
      ...extraHeaders,
    };

    const sortedNames = Object.keys(headers)
      .map((k) => k.toLowerCase())
      .sort();
    const normalized = {};
    for (const [k, v] of Object.entries(headers)) {
      normalized[k.toLowerCase()] = String(v).trim().replace(/\s+/g, " ");
    }

    const canonicalHeaders = sortedNames
      .map((name) => `${name}:${normalized[name]}\n`)
      .join("");
    const signedHeaders = sortedNames.join(";");

    const canonicalRequest = [
      method.toUpperCase(),
      url.pathname,
      url.searchParams.toString(),
      canonicalHeaders,
      signedHeaders,
      payloadHash,
    ].join("\n");

    const credentialScope = `${dateStamp}/${this.region}/${this.service}/aws4_request`;
    const stringToSign = [
      "AWS4-HMAC-SHA256",
      amzDate,
      credentialScope,
      sha256Hex(canonicalRequest),
    ].join("\n");

    const kDate = hmac(`AWS4${this.secretAccessKey}`, dateStamp);
    const kRegion = hmac(kDate, this.region);
    const kService = hmac(kRegion, this.service);
    const kSigning = hmac(kService, "aws4_request");
    const signature = createHmac("sha256", kSigning)
      .update(stringToSign)
      .digest("hex");

    const authorization =
      `AWS4-HMAC-SHA256 Credential=${this.accessKeyId}/${credentialScope}, ` +
      `SignedHeaders=${signedHeaders}, Signature=${signature}`;

    const outHeaders = {};
    for (const [k, v] of Object.entries(headers)) {
      if (k.toLowerCase() !== "host") outHeaders[k] = v;
    }
    outHeaders["Authorization"] = authorization;
    return outHeaders;
  }

  async requestWithRetry(fn, label) {
    let lastErr;
    for (let attempt = 1; attempt <= 3; attempt++) {
      try {
        const res = await fn();
        if (res.status === 429 || res.status >= 500) {
          const text = await res.text().catch(() => "");
          throw new Error(`HTTP ${res.status} on ${label}: ${text.slice(0, 200)}`);
        }
        return res;
      } catch (err) {
        lastErr = err;
        if (attempt < 3) {
          const waitMs = 300 * 2 ** (attempt - 1);
          await new Promise((r) => setTimeout(r, waitMs));
        }
      }
    }
    throw lastErr;
  }

  async exists(key) {
    const url = this.buildObjectUrl(key);
    const emptyHash = sha256Hex(Buffer.alloc(0));
    const res = await this.requestWithRetry(() => {
      const headers = this.signHeaders({
        method: "HEAD",
        url,
        payloadHash: emptyHash,
      });
      return fetch(url, { method: "HEAD", headers });
    }, `HEAD ${key}`);
    if (res.status === 200) return true;
    if (res.status === 404) return false;
    const body = await res.text().catch(() => "");
    throw new Error(`Unexpected HEAD ${res.status} for ${key}: ${body.slice(0, 200)}`);
  }

  async put(key, bodyBuffer, contentType, cacheControl) {
    const url = this.buildObjectUrl(key);
    const payloadHash = sha256Hex(bodyBuffer);
    const res = await this.requestWithRetry(() => {
      const headers = this.signHeaders({
        method: "PUT",
        url,
        payloadHash,
        extraHeaders: {
          "content-type": contentType,
          "cache-control": cacheControl,
        },
      });
      return fetch(url, {
        method: "PUT",
        headers,
        body: bodyBuffer,
      });
    }, `PUT ${key}`);
    if (!res.ok) {
      const text = await res.text().catch(() => "");
      throw new Error(`PUT ${key} failed (${res.status}): ${text.slice(0, 300)}`);
    }
  }
}

async function runPool(items, concurrency, worker) {
  let index = 0;
  const workers = Array.from(
    { length: Math.min(concurrency, items.length) },
    async () => {
      while (true) {
        const i = index++;
        if (i >= items.length) return;
        await worker(items[i], i);
      }
    }
  );
  await Promise.all(workers);
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const srcRoot = resolve(opts.src);
  const srcInfo = await stat(srcRoot);
  if (!srcInfo.isDirectory()) {
    throw new Error(`--src is not a directory: ${srcRoot}`);
  }

  const outFile = resolve(opts.out);
  const filePaths = await walkFiles(srcRoot);
  console.log(`Scanning ${filePaths.length} files in ${srcRoot}...`);

  const entries = new Array(filePaths.length);
  let hashed = 0;
  let totalBytes = 0;

  await runPool(filePaths, opts.concurrency, async (absPath, idx) => {
    const [fullHash, fileStat] = await Promise.all([
      opts.direct ? Promise.resolve("") : sha256File(absPath),
      stat(absPath),
    ]);
    const relPosix = relative(srcRoot, absPath).split("\\").join("/");
    const lastSlash = relPosix.lastIndexOf("/");
    const relDir = lastSlash >= 0 ? relPosix.slice(0, lastSlash) : "";
    const name = lastSlash >= 0 ? relPosix.slice(lastSlash + 1) : relPosix;
    const dir = relDir ? `assets/${relDir}` : "assets";
    let mapVal;
    let key;
    if (opts.direct) {
      if (!name.includes(".")) {
        console.warn(`Warning: dotless filename in --direct mode may not resolve as literal: ${dir}/${name}`);
      }
      mapVal = name;
      key = `${dir}/${name}`;
    } else {
      mapVal = fullHash.slice(0, 8);
      key = publishedPath(dir, name, mapVal);
    }

    entries[idx] = {
      absPath,
      dir,
      name,
      mapVal,
      key,
      size: fileStat.size,
      contentType: contentTypeFor(name),
    };
    totalBytes += fileStat.size;
    hashed++;
    if (hashed % 1000 === 0 || hashed === filePaths.length) {
      console.log(`${opts.direct ? "Scanned" : "Hashed"} ${hashed}/${filePaths.length} files...`);
    }
  });

  const dirs = {};
  for (const item of entries) {
    if (!dirs[item.dir]) dirs[item.dir] = {};
    dirs[item.dir][item.name] = item.mapVal;
  }
  const assetMap = { v: 1, dirs };
  const mapJson = JSON.stringify(assetMap) + "\n";

  await mkdir(dirname(outFile), { recursive: true });
  await writeFile(outFile, mapJson, "utf8");

  const sizeMb = (totalBytes / (1024 * 1024)).toFixed(2);
  console.log(
    `Generated ${outFile}: ${entries.length} assets across ${Object.keys(dirs).length} dirs (${sizeMb} MiB)`
  );
  for (const sample of entries.slice(0, 5)) {
    console.log(`  sample: /${sample.dir}/${sample.name} -> ${sample.key}`);
  }

  if (opts.direct || opts.dryRun) {
    console.log(`${opts.direct ? "Direct map" : "Dry-run"} complete (no network calls made).`);
    return;
  }

  const accountId = process.env.R2_ACCOUNT_ID?.trim();
  const bucket = process.env.R2_BUCKET?.trim();
  const accessKeyId = process.env.R2_ACCESS_KEY_ID?.trim();
  const secretAccessKey = process.env.R2_SECRET_ACCESS_KEY?.trim();
  const endpoint =
    process.env.R2_ENDPOINT?.trim() ||
    (accountId ? `https://${accountId}.r2.cloudflarestorage.com` : "");

  if (!endpoint || !bucket || !accessKeyId || !secretAccessKey) {
    throw new Error(
      "Missing R2 env vars. Required: R2_ACCOUNT_ID (or R2_ENDPOINT), R2_BUCKET, R2_ACCESS_KEY_ID, R2_SECRET_ACCESS_KEY"
    );
  }

  const client = new R2Client({
    endpoint,
    bucket,
    accessKeyId,
    secretAccessKey,
  });

  let uploaded = 0;
  let skipped = 0;
  let processed = 0;

  await runPool(entries, opts.concurrency, async (item) => {
    const alreadyExists = await client.exists(item.key);
    if (alreadyExists) {
      skipped++;
    } else {
      const body = await readFile(item.absPath);
      await client.put(
        item.key,
        body,
        item.contentType,
        "public, max-age=31536000, immutable"
      );
      uploaded++;
    }
    processed++;
    if (processed % 200 === 0 || processed === entries.length) {
      console.log(
        `R2 sync ${processed}/${entries.length} (uploaded=${uploaded}, skipped=${skipped})`
      );
    }
  });

  const mapKey = posix.normalize("asset-map.json");
  await client.put(
    mapKey,
    Buffer.from(mapJson, "utf8"),
    "application/json; charset=utf-8",
    "public, max-age=60"
  );
  console.log(
    `Published ${mapKey} to R2 bucket '${bucket}' (uploaded=${uploaded}, skipped=${skipped}).`
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});

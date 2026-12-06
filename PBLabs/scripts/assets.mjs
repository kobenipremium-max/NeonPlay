import fs from 'node:fs';
import path from 'node:path';
import { pipeline } from 'node:stream/promises';
import { execSync, execFileSync } from 'node:child_process';

function parseArgs(argv) {
  let tag = null;
  let repo = null;

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];

    if (arg === '--tag' && argv[i + 1] && !argv[i + 1].startsWith('-')) {
      tag = argv[i + 1].trim();
      i++;
    } else if (arg.startsWith('--tag=')) {
      tag = arg.slice('--tag='.length).trim();
    } else if (arg === '--repo' && argv[i + 1] && !argv[i + 1].startsWith('-')) {
      repo = argv[i + 1].trim();
      i++;
    } else if (arg.startsWith('--repo=')) {
      repo = arg.slice('--repo='.length).trim();
    } else if (arg.startsWith('--') && arg !== '--assets') {
      const candidate = arg.slice(2).trim();
      if (candidate) {
        tag = candidate;
      }
    }
  }

  return { tag, repo };
}

function parseGithubOwnerRepo(rawUrl) {
  if (!rawUrl) return null;
  const trimmed = rawUrl.trim();
  const httpsMatch = trimmed.match(/github\.com\/([^/\s]+\/[^/\s]+?)(?:\.git)?\/?$/i);
  if (httpsMatch) return httpsMatch[1];
  const sshMatch = trimmed.match(/github\.com:([^/\s]+\/[^/\s]+?)(?:\.git)?$/i);
  if (sshMatch) return sshMatch[1];
  return null;
}

function detectRepo(explicitRepo) {
  if (explicitRepo) return explicitRepo;
  if (process.env.PB_ASSETS_REPO?.trim()) return process.env.PB_ASSETS_REPO.trim();
  try {
    const remoteUrl = execSync('git remote get-url origin', {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    });
    return parseGithubOwnerRepo(remoteUrl);
  } catch {
    return null;
  }
}

const { tag: TAG, repo: EXPLICIT_REPO } = parseArgs(process.argv.slice(2));
const REPO = detectRepo(EXPLICIT_REPO);
const PUBLIC_DIR = path.resolve('public');
const TARGET_ASSETS_DIR = path.join(PUBLIC_DIR, 'assets');

function getHeaders() {
  const headers = {
    'User-Agent': 'pb-neon-assets-download',
    Accept: 'application/vnd.github+json',
  };
  if (process.env.GITHUB_TOKEN) {
    headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  }
  return headers;
}

async function listAvailableTags(repo) {
  try {
    const res = await fetch(`https://api.github.com/repos/${repo}/releases`, {
      headers: getHeaders(),
    });
    if (!res.ok) return [];
    const releases = await res.json();
    return Array.isArray(releases) ? releases.map((r) => r.tag_name) : [];
  } catch {
    return [];
  }
}

function extractZip(destPath, publicDir) {
  try {
    execFileSync('tar', ['-xf', destPath, '-C', publicDir], { stdio: 'inherit' });
    return;
  } catch {
    /* fallback below */
  }
  if (process.platform === 'win32') {
    execSync(
      `powershell -NoProfile -Command "Expand-Archive -LiteralPath '${destPath.replace(/'/g, "''")}' -DestinationPath '${publicDir.replace(/'/g, "''")}' -Force"`,
      { stdio: 'inherit' }
    );
  } else {
    execFileSync('unzip', ['-o', destPath, '-d', publicDir], { stdio: 'inherit' });
  }
}

async function main() {
  if (!REPO) {
    console.error('Could not detect GitHub repository from `git remote get-url origin`.');
    console.error('Pass `--repo <owner/repo>` or set `PB_ASSETS_REPO=<owner/repo>`.');
    process.exitCode = 1;
    return;
  }

  const releaseUrl = TAG
    ? `https://api.github.com/repos/${REPO}/releases/tags/${encodeURIComponent(TAG)}`
    : `https://api.github.com/repos/${REPO}/releases/latest`;

  console.log(`Checking release for ${REPO} (${TAG ? `Tag: ${TAG}` : 'latest'})...`);

  const response = await fetch(releaseUrl, { headers: getHeaders() });

  if (!response.ok) {
    console.error(`Failed to fetch release data: ${response.statusText} (${response.status})`);
    if (response.status === 404) {
      const tags = await listAvailableTags(REPO);
      if (tags.length > 0) {
        console.error(`Available tags: ${tags.join(', ')}`);
      } else {
        console.error('No published releases found (or repo is private and GITHUB_TOKEN is missing).');
      }
    }
    process.exitCode = 1;
    return;
  }

  const release = await response.json();
  const assets = release.assets || [];
  const zipAssets = assets.filter((asset) => asset.name.endsWith('.zip'));

  if (zipAssets.length === 0) {
    console.log(`No .zip files found in release ${release.tag_name ?? TAG ?? 'latest'}.`);
    return;
  }

  fs.mkdirSync(PUBLIC_DIR, { recursive: true });

  for (const asset of zipAssets) {
    const destPath = path.join(PUBLIC_DIR, asset.name);
    const sizeMb = asset.size ? ` (${(asset.size / (1024 * 1024)).toFixed(1)} MB)` : '';
    console.log(`Downloading: ${asset.name}${sizeMb}...`);

    const assetRes = await fetch(asset.browser_download_url, {
      headers: getHeaders(),
    });
    if (!assetRes.ok || !assetRes.body) {
      console.error(`Failed to download ${asset.name}: ${assetRes.statusText}`);
      process.exitCode = 1;
      continue;
    }

    const fileStream = fs.createWriteStream(destPath);
    await pipeline(assetRes.body, fileStream);
    console.log(`Downloaded: ${destPath}`);

    console.log(`Extracting ${asset.name} to ${PUBLIC_DIR}...`);
    try {
      extractZip(destPath, PUBLIC_DIR);
      fs.unlinkSync(destPath);
      console.log(`Extracted & cleaned up: ${asset.name}`);
    } catch (err) {
      console.error(`Failed to extract ${asset.name}:`, err instanceof Error ? err.message : String(err));
      process.exitCode = 1;
    }
  }

  if (!process.exitCode) {
    console.log(`All assets (${release.tag_name ?? TAG ?? 'latest'}) ready in ${TARGET_ASSETS_DIR}!`);
  }
}

main().catch((err) => {
  console.error('An error occurred:', err);
  process.exitCode = 1;
});

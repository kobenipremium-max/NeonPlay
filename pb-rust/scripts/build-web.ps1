$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot
Set-Location $RootDir

$LockPath = Join-Path $RootDir "Cargo.lock"
if (-not (Test-Path $LockPath)) {
    Write-Host "Generating Cargo.lock..."
    cargo generate-lockfile
}

$LockText = Get-Content $LockPath -Raw
$Match = [regex]::Match($LockText, '(?ms)\[\[package\]\]\s*name\s*=\s*"wasm-bindgen"\s*version\s*=\s*"([^"]+)"')
if (-not $Match.Success) {
    throw "Could not find wasm-bindgen version in Cargo.lock"
}
$WbgVer = $Match.Groups[1].Value
Write-Host "Target wasm-bindgen version from Cargo.lock: $WbgVer"

$NeedInstall = $true
$WbgCmd = Get-Command wasm-bindgen -ErrorAction SilentlyContinue
if ($WbgCmd) {
    $Current = (& wasm-bindgen --version) 2>&1
    if ($Current -match [regex]::Escape($WbgVer)) {
        $NeedInstall = $false
        Write-Host "Found matching $Current"
    } else {
        Write-Host "Installed $Current differs from $WbgVer; updating wasm-bindgen-cli..."
    }
}

if ($NeedInstall) {
    cargo install wasm-bindgen-cli --version $WbgVer --locked
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to install wasm-bindgen-cli $WbgVer"
    }
}

Write-Host "Building pb-client for wasm32-unknown-unknown (release)..."
cargo build --release --target wasm32-unknown-unknown -p pb-client
if ($LASTEXITCODE -ne 0) {
    throw "cargo build wasm32 failed"
}

$OutDir = Join-Path $RootDir "web-dist"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$WasmPath = Join-Path $RootDir "target\wasm32-unknown-unknown\release\pb-client.wasm"
Write-Host "Running wasm-bindgen -> $OutDir"
wasm-bindgen --out-dir $OutDir --out-name pb-client --target web --no-typescript $WasmPath
if ($LASTEXITCODE -ne 0) {
    throw "wasm-bindgen failed"
}

foreach ($WebFile in @("index.html", "sw.js", "rtc-bridge.js", "manifest.json", "asset-map.json", "neon.css", "mobile.css", "neon-portal.css", "neon-hud.css", "pb-cursor.cur")) {
    $Src = Join-Path $RootDir ("web\" + $WebFile)
    if (Test-Path $Src) {
        Copy-Item $Src (Join-Path $OutDir $WebFile) -Force
    }
}

Write-Host "Web bundle ready in $OutDir"
Get-ChildItem $OutDir | Select-Object Name, Length

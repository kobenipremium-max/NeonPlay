$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $scriptDir "..\..")
$pbGoDir = Join-Path $repoRoot "pb-go"
$matchDataSrc = Join-Path $repoRoot "PBLabs\src\host\data\matchData.json"
$runtimeSrc = Join-Path $repoRoot "PBLabs\server\runtime"
$gmPanelSrc = Join-Path $repoRoot "gm-panel"
$downloadsSrc = Join-Path $repoRoot "downloads"
$distDir = Join-Path $scriptDir "dist"

New-Item -ItemType Directory -Force -Path $distDir | Out-Null

Write-Host "Building static Linux amd64 pb-server and pb-match binaries..."
Push-Location $pbGoDir
try {
  $env:CGO_ENABLED = "0"
  $env:GOOS = "linux"
  $env:GOARCH = "amd64"
  go build -trimpath -ldflags="-s -w" -o (Join-Path $distDir "pb-server") ./cmd/pb-server
  go build -trimpath -ldflags="-s -w" -o (Join-Path $distDir "pb-match") ./cmd/pb-match
}
finally {
  Remove-Item Env:\CGO_ENABLED -ErrorAction SilentlyContinue
  Remove-Item Env:\GOOS -ErrorAction SilentlyContinue
  Remove-Item Env:\GOARCH -ErrorAction SilentlyContinue
  Pop-Location
}

Copy-Item -Force $matchDataSrc (Join-Path $distDir "matchData.json")
Copy-Item -Force (Join-Path $scriptDir "Dockerfile.server") (Join-Path $distDir "Dockerfile.server")
Copy-Item -Force (Join-Path $scriptDir "Dockerfile.match") (Join-Path $distDir "Dockerfile.match")
Copy-Item -Force (Join-Path $scriptDir "compose.vps-full.yml") (Join-Path $distDir "compose.vps-full.yml")
Copy-Item -Force (Join-Path $scriptDir "Caddyfile") (Join-Path $distDir "Caddyfile")
Copy-Item -Force (Join-Path $scriptDir ".env.example") (Join-Path $distDir ".env.example")
Copy-Item -Force (Join-Path $scriptDir "publish-r2.mjs") (Join-Path $distDir "publish-r2.mjs")

$runtimeDst = Join-Path $distDir "runtime"
if (Test-Path $runtimeDst) { Remove-Item -Recurse -Force $runtimeDst }
Copy-Item -Recurse -Force $runtimeSrc $runtimeDst

$gmPanelDst = Join-Path $distDir "gm-panel"
if (Test-Path $gmPanelDst) { Remove-Item -Recurse -Force $gmPanelDst }
Copy-Item -Recurse -Force $gmPanelSrc $gmPanelDst

$webDistDst = Join-Path $distDir "web-dist"
New-Item -ItemType Directory -Force -Path $webDistDst | Out-Null

$downloadsDst = Join-Path $distDir "downloads"
New-Item -ItemType Directory -Force -Path $downloadsDst | Out-Null
if (Test-Path $downloadsSrc) {
  Copy-Item -Recurse -Force (Join-Path $downloadsSrc "*") $downloadsDst
}

Write-Host "VPS full-stack pack ready at $distDir"

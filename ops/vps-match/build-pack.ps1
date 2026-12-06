$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $scriptDir "..\..")
$pbGoDir = Join-Path $repoRoot "pb-go"
$matchDataSrc = Join-Path $repoRoot "PBLabs\src\host\data\matchData.json"
$distDir = Join-Path $scriptDir "dist"

New-Item -ItemType Directory -Force -Path $distDir | Out-Null

Write-Host "Building static Linux amd64 pb-match binary..."
Push-Location $pbGoDir
try {
  $env:CGO_ENABLED = "0"
  $env:GOOS = "linux"
  $env:GOARCH = "amd64"
  go build -trimpath -ldflags="-s -w" -o (Join-Path $distDir "pb-match") ./cmd/pb-match
}
finally {
  Remove-Item Env:\CGO_ENABLED -ErrorAction SilentlyContinue
  Remove-Item Env:\GOOS -ErrorAction SilentlyContinue
  Remove-Item Env:\GOARCH -ErrorAction SilentlyContinue
  Pop-Location
}

Copy-Item -Force $matchDataSrc (Join-Path $distDir "matchData.json")
Copy-Item -Force (Join-Path $scriptDir "Dockerfile") (Join-Path $distDir "Dockerfile")
Copy-Item -Force (Join-Path $scriptDir "compose.vps.yml") (Join-Path $distDir "compose.vps.yml")
Copy-Item -Force (Join-Path $scriptDir "Caddyfile") (Join-Path $distDir "Caddyfile")
Copy-Item -Force (Join-Path $scriptDir ".env.example") (Join-Path $distDir ".env.example")

Write-Host "VPS pack ready at $distDir"

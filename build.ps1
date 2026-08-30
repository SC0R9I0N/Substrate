#!/usr/bin/env pwsh
# build.ps1 — produce a release build and collect installers into dist/.
#
# Runs `cargo tauri build`, then copies the generated .exe / .msi / .nsis
# bundles from src-tauri/target/release/bundle/ into dist/ and prints the path.

$ErrorActionPreference = "Stop"

Write-Host "Building Ares (release)..." -ForegroundColor Cyan
cargo tauri build @args

$root = $PSScriptRoot
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null

# Tauri places bundles under target/release/bundle/{msi,nsis}; the raw exe lives
# in target/release. The workspace target dir is at the repo root.
$releaseDir = Join-Path $root "target/release"
$bundleDir = Join-Path $releaseDir "bundle"

$copied = @()
foreach ($pattern in @("ares.exe")) {
  $exe = Join-Path $releaseDir $pattern
  if (Test-Path $exe) { Copy-Item $exe $dist -Force; $copied += (Join-Path $dist $pattern) }
}
if (Test-Path $bundleDir) {
  Get-ChildItem -Path $bundleDir -Recurse -Include *.msi, *.exe -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName $dist -Force
    $copied += (Join-Path $dist $_.Name)
  }
}

Write-Host "`nArtifacts copied to: $dist" -ForegroundColor Green
$copied | ForEach-Object { Write-Host "  $_" }
if ($copied.Count -eq 0) {
  Write-Warning "No artifacts found. Check the cargo tauri build output above."
}

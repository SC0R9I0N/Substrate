#!/usr/bin/env pwsh
# dev.ps1 — run Ares in hot-reload development mode.
#
# Opens the full UI window with a live PTY session. Requires the Tauri CLI
# (`cargo install tauri-cli --version "^2.0"`).

$ErrorActionPreference = "Stop"
Write-Host "Starting Ares (cargo tauri dev)..." -ForegroundColor Cyan
cargo tauri dev @args

#!/usr/bin/env pwsh
# test-core.ps1 — run the terminal-engine unit tests in isolation.

$ErrorActionPreference = "Stop"
Write-Host "Testing ares-core..." -ForegroundColor Cyan
cargo test -p ares-core @args

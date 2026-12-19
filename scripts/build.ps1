# Bangun web UI (trunk) lalu server kalitune (release). Berhenti saat ada galat.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    cargo clippy -p kalitune-web --target wasm32-unknown-unknown -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "clippy (wasm32) gagal (kode $LASTEXITCODE)" }
} finally { Pop-Location }

Push-Location (Join-Path $root 'crates/web')
try {
    trunk build --release
    if ($LASTEXITCODE -ne 0) { throw "trunk build gagal (kode $LASTEXITCODE)" }
} finally { Pop-Location }

Push-Location $root
try {
    cargo build --release -p kalitune-server
    if ($LASTEXITCODE -ne 0) { throw "cargo build gagal (kode $LASTEXITCODE)" }
} finally { Pop-Location }

Write-Host "Selesai: target/release/kalitune.exe"

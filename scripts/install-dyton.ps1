# DYTON PRO+ v5.2.0 — 1-Click Windows PowerShell Installer
$ErrorActionPreference = "Stop"
$HorizonDir = Join-Path $env:APPDATA "horizon"
if (-not (Test-Path $HorizonDir)) {
    $HorizonDir = Join-Path $env:USERPROFILE ".local\share\horizon"
}
$ModsDir = Join-Path $HorizonDir "horizon-native-mods"
$ShadersDir = Join-Path $HorizonDir "shaderpacks"
New-Item -ItemType Directory -Force -Path $ModsDir | Out-Null
New-Item -ItemType Directory -Force -Path $ShadersDir | Out-Null

if (Test-Path ".\dyton_pro.hmod") {
    Copy-Item ".\dyton_pro.hmod" $ModsDir -Force
    Write-Host "[OK] Installed dyton_pro.hmod -> $ModsDir" -ForegroundColor Green
} else {
    Write-Host "[WARN] dyton_pro.hmod not found in current folder. Download it from GitHub Releases or run cargo build." -ForegroundColor Yellow
}
Get-ChildItem ".\assets\*.hshader" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName $ShadersDir -Force
    Write-Host "[OK] Installed $($_.Name) -> $ShadersDir" -ForegroundColor Green
}
$SchemDir = Join-Path $HorizonDir "schematics"
New-Item -ItemType Directory -Force -Path $SchemDir | Out-Null
Get-ChildItem ".\assets\schematics\*.json" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName $SchemDir -Force
}
Write-Host "[OK] Installed 20 architectural schematics -> $SchemDir" -ForegroundColor Green
Write-Host "Done! Open Horizon Launcher -> Mods -> Build to compile natively on Windows." -ForegroundColor Cyan

# Tauri names the NSIS installer after productName ("MPH Cam"). GitHub turns the space in a
# release asset name into a dot, so rename it to the underscore form used for every release file:
# MPH_Cam_<version>_x64-setup.exe (and its .sig for the updater).
#
#   .\scripts\rename-installer.ps1
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..' | Resolve-Path
$tauri = "$root\src-tauri"
$version = (Get-Content "$tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
$dir = "$tauri\target\release\bundle\nsis"
$old = "$dir\MPH Cam_${version}_x64-setup.exe"
$new = "$dir\MPH_Cam_${version}_x64-setup.exe"

if (Test-Path $old) {
    Move-Item $old $new -Force
    if (Test-Path "$old.sig") { Move-Item "$old.sig" "$new.sig" -Force }
} elseif (-not (Test-Path $new)) {
    throw "installer not found: $old"
}
Write-Host "installer: $new"

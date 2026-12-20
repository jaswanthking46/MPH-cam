# Apply-MPHcam-Icon.ps1
# Re-applies D:\MPHcam\MPH.ico to the installed MPH Cam executable.
# Run this again after installing an MPH Cam update (the installer ships its own icon).
#
#   powershell -ExecutionPolicy Bypass -File .\Apply-MPHcam-Icon.ps1

$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'MPH Cam.exe'
$ico = Join-Path $PSScriptRoot 'MPH.ico'
$rcedit = Join-Path $PSScriptRoot 'rcedit.exe'

foreach ($f in @($exe, $ico, $rcedit)) {
    if (-not (Test-Path $f)) { throw "Missing: $f" }
}

Get-Process 'MPH Cam' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2
& $rcedit $exe --set-icon $ico
if ($LASTEXITCODE -ne 0) { throw "rcedit failed with exit code $LASTEXITCODE" }
Write-Host "Icon applied to $exe" -ForegroundColor Green
Start-Process $exe

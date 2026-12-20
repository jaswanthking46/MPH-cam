# Allow-MPHcam-Firewall.ps1
# Allows MPHcam's bundled adb.exe through Windows Firewall, so adb's mDNS discovery
# (used for Android "Wireless debugging") can receive the phone's announcements.
# Without this, a "Public" network profile silently blocks them and MPHcam says the
# phone "did not announce itself".
#
# Run as Administrator:
#   Right-click this file -> Run with PowerShell, or
#   powershell -ExecutionPolicy Bypass -File .\Allow-MPHcam-Firewall.ps1

$ErrorActionPreference = 'Stop'

$adb = Join-Path $PSScriptRoot 'resources\adb.exe'
if (-not (Test-Path $adb)) { throw "adb.exe not found at $adb" }

foreach ($name in 'MPHcam adb (in)','MPHcam adb (out)') {
    Remove-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue
}

New-NetFirewallRule -DisplayName 'MPHcam adb (in)'  -Direction Inbound  -Program $adb -Action Allow -Profile Private | Out-Null
New-NetFirewallRule -DisplayName 'MPHcam adb (out)' -Direction Outbound -Program $adb -Action Allow -Profile Private | Out-Null

# Restart the adb server so mDNS discovery binds again with the new rules.
& $adb kill-server | Out-Null
& $adb start-server | Out-Null

Write-Host "Firewall rules added for $adb and the adb server was restarted." -ForegroundColor Green
Start-Sleep -Seconds 2
Write-Host "mDNS services now:"
& $adb mdns services

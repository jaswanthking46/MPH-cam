# Repair-MPHcam-WiFi.ps1
# Reconnects the phone to MPHcam over Wi-Fi without relying on mDNS discovery
# (which Windows can block on a "Public" network).
#
# How it works:
#   - If the phone is already reachable over adb (USB or a previous Wi-Fi link),
#     it turns on plain TCP adb (port 5555) on the phone and connects to its Wi-Fi IP.
#   - If nothing is connected, it tries the mDNS-discovered address as a fallback.
#
# Run it from PowerShell:  powershell -ExecutionPolicy Bypass -File .\Repair-MPHcam-WiFi.ps1
# If the phone was rebooted, plug in the USB cable once and run it again.

$ErrorActionPreference = 'Stop'

$adb = Join-Path $PSScriptRoot 'resources\adb.exe'
if (-not (Test-Path $adb)) { $adb = 'adb' }
$port = 5555

function Get-WifiIp([string]$serial) {
    $out = & $adb -s $serial shell "ip -f inet addr show wlan0" 2>$null
    foreach ($line in ($out -split "`r?`n")) {
        if ($line -match 'inet\s+(\d+\.\d+\.\d+\.\d+)') { return $Matches[1] }
    }
    $route = & $adb -s $serial shell "ip route" 2>$null
    foreach ($line in ($route -split "`r?`n")) {
        if ($line -match 'wlan.*src\s+(\d+\.\d+\.\d+\.\d+)') { return $Matches[1] }
    }
    return $null
}

& $adb start-server | Out-Null

# Ready devices, from "adb devices" lines like: SERIAL    device
$serials = & $adb devices |
    ForEach-Object { if ($_ -match '^(\S+)\s+device\s*$') { $Matches[1] } }

$target = $null
if ($serials) { $target = @($serials)[0] }

if ($target) {
    $ip = Get-WifiIp $target
    if (-not $ip) {
        Write-Host "Could not read the phone's Wi-Fi IP (is Wi-Fi on the phone on?)" -ForegroundColor Yellow
        exit 1
    }
    Write-Host "Phone found ($target), Wi-Fi IP $ip. Switching adb to TCP port $port ..."
    & $adb -s $target tcpip $port | Out-Null
    Start-Sleep -Seconds 3
    $address = "${ip}:$port"
    $result = & $adb connect $address 2>&1
    Start-Sleep -Seconds 2
    if ((& $adb devices) -match [regex]::Escape($address) + '\s+device') {
        Write-Host "Connected over Wi-Fi at $address" -ForegroundColor Green
        exit 0
    }
    Write-Host "Connect failed: $result" -ForegroundColor Red
    exit 1
}

# Nothing connected: try the mDNS-announced address.
$line = & $adb mdns services 2>$null | Select-String '_adb-tls-connect'
if ($line) {
    $address = ($line.ToString().Trim() -split '\s+')[-1]
    Write-Host "Found via mDNS: $address"
    & $adb connect $address | Out-Null
    Start-Sleep -Seconds 2
    if ((& $adb devices) -match [regex]::Escape($address)) {
        Write-Host "Connected over Wi-Fi at $address" -ForegroundColor Green
        exit 0
    }
}

Write-Host "No phone reachable. Plug the USB cable in once, then run this script again." -ForegroundColor Yellow
exit 1

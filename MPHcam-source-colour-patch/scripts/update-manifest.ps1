# Writes latest.json, the updater manifest attached to every release: the version, its notes and,
# per target, the download URL and signature. The app reads it from
# https://github.com/jaswanthking46/MPH-cam/releases/latest/download/latest.json
#   windows-x86_64            the installer (installed copies)
#   windows-x86_64-portable   the portable zip (see portable.ps1)
#
#   .\scripts\update-manifest.ps1 -Tag v0.3.1 [-BaseUrl http://127.0.0.1:8000] [-Out latest.json]
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$BaseUrl = "https://github.com/jaswanthking46/MPH-cam/releases/download/$Tag",
    [string]$Out
)
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..' | Resolve-Path
$bundle = "$root\src-tauri\target\release\bundle"
if (-not $Out) { $Out = "$bundle\latest.json" }

function Entry($file) {
    if (-not (Test-Path "$file.sig")) { throw "$file.sig is missing: build with TAURI_SIGNING_PRIVATE_KEY set" }
    # GitHub replaces the space in the asset name with a dot, so the download URL uses that name.
    $asset = (Split-Path $file -Leaf).Replace(' ', '.')
    @{ url = "$BaseUrl/$([uri]::EscapeDataString($asset))"; signature = (Get-Content "$file.sig" -Raw).Trim() }
}

# By version: the bundle folder keeps the installers of earlier builds too.
$version = $Tag.TrimStart('v')
$installer = Get-Item "$bundle\nsis\MPH Cam_${version}_x64-setup.exe" -ErrorAction SilentlyContinue
$portable = Get-Item "$bundle\portable\MPH Cam_${version}_x64-portable.zip" -ErrorAction SilentlyContinue
if (-not $installer -or -not $portable) { throw "build the $version installer and portable zip first" }

$notesFile = "$root\docs\releases\$Tag.md"
$notesText = ''
if (Test-Path $notesFile) {
    $notesText = [IO.File]::ReadAllText($notesFile, [Text.Encoding]::UTF8)
}
$manifest = [ordered]@{
    version   = $version
    notes     = [string]$notesText
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        'windows-x86_64'          = Entry $installer.FullName
        'windows-x86_64-portable' = Entry $portable.FullName
    }
}
$json = $manifest | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($Out, $json, [Text.UTF8Encoding]::new($false))
Write-Host "manifest: $Out"

# Build MPH Cam on Windows. This script builds only; it does NOT install the app,
# register the virtual camera, or change Windows settings.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

function Require-Command([string]$Name, [string]$Help) {
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        throw "$Name is required but was not found. $Help"
    }
}

Require-Command 'node' 'Install Node.js 24 LTS, then reopen PowerShell.'
Require-Command 'pnpm' 'Enable/install pnpm (Corepack is included with Node.js), then reopen PowerShell.'
Require-Command 'cargo' 'Install Rust stable using the official rustup installer, then reopen PowerShell.'
Require-Command 'rustc' 'Install Rust stable using the official rustup installer, then reopen PowerShell.'

$nodeMajor = [int]((node -p "process.versions.node").Split('.')[0])
if ($nodeMajor -lt 24) { throw "Node.js 24 or newer is required. Found Node.js $nodeMajor." }

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) {
    throw 'Visual Studio 2022 or newer with the Desktop development with C++ workload is required.'
}
$vs = & $vswhere -latest -products '*' -requires Microsoft.Component.MSBuild -property installationPath
if (-not $vs) { throw 'MSVC Build Tools were not found. Install Visual Studio 2022 or newer with Desktop development with C++.' }

Write-Host '1/6 Installing JavaScript dependencies (project-local only)...' -ForegroundColor Cyan
pnpm install --frozen-lockfile
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Write-Host '2/6 Building the Windows virtual-camera components...' -ForegroundColor Cyan
& "$root\scripts\vcam-build.ps1"
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Write-Host '3/6 Staging Android platform-tools and camera resources...' -ForegroundColor Cyan
& "$root\scripts\stage-resources.ps1" -Download
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Write-Host '4/6 Checking the frontend...' -ForegroundColor Cyan
pnpm check
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Write-Host '5/6 Running Rust tests...' -ForegroundColor Cyan
Push-Location "$root\src-tauri"
try {
    cargo test --release
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally { Pop-Location }

Write-Host '6/6 Building MPH Cam installer and portable ZIP...' -ForegroundColor Cyan
if ($env:TAURI_SIGNING_PRIVATE_KEY) {
    # A signing key is set (the key text, one line): build signed files and the updater manifest.
    pnpm tauri build
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & "$root\scripts\rename-installer.ps1"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & "$root\scripts\portable.ps1"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & "$root\scripts\update-manifest.ps1" -Tag "v$((Get-Content "$root\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version)"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} else {
    Write-Host 'No signing key set: this build cannot be used for auto-updates.' -ForegroundColor Yellow
    $noUpdaterConfig = Join-Path $env:TEMP 'mphcam-no-updater-artifacts.json'
    '{"bundle":{"createUpdaterArtifacts":false}}' | Set-Content -Encoding ascii $noUpdaterConfig
    pnpm tauri build --config $noUpdaterConfig
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & "$root\scripts\rename-installer.ps1"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & "$root\scripts\portable.ps1"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

Write-Host ''
Write-Host 'Build complete. Nothing was installed and the camera was not registered.' -ForegroundColor Green
Write-Host "Installer: $root\src-tauri\target\release\bundle\nsis"
Write-Host "Portable ZIP: $root\src-tauri\target\release\bundle\portable"

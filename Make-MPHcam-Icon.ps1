# Make-MPHcam-Icon.ps1
# Builds a full multi-size MPHcam icon set from D:\MPHcam\MPH-original.ico
# (the prepared 32x21 emblem bitmap), keeping its artwork and aspect ratio.
#
# Outputs:
#   D:\MPHcam\MPH.ico                 full icon set (16..256)
#   D:\MPHcam\icons-out\*.png         previews / source icons
#   src-tauri\icons\icon.ico, 32x32.png, 64x64.png, 128x128.png,
#   128x128@2x.png, icon.png, Square*Logo.png, StoreLogo.png

param(
    [string]$Source = 'D:\MPHcam\MPH-original.ico',
    [string]$PreviewDir = 'D:\MPHcam\icons-out',
    [string]$IconsDir = 'D:\MPHcam\MPHcam-source-colour-patch\src-tauri\icons',
    [string]$IcoOut = 'D:\MPHcam\MPH.ico'
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# ---------- read the prepared .ico (single DIB entry) ----------
$b = [IO.File]::ReadAllBytes($Source)
if ([BitConverter]::ToUInt16($b, 2) -ne 1) { throw "Not an icon: $Source" }
$count = [BitConverter]::ToUInt16($b, 4)
$entry = 6
$imgLen = [BitConverter]::ToUInt32($b, $entry + 8)
$imgOff = [BitConverter]::ToUInt32($b, $entry + 12)
"source icon entries: $count, first image $imgLen bytes at $imgOff"

$off = $imgOff
$hdr = [BitConverter]::ToInt32($b, $off)
$w = [BitConverter]::ToInt32($b, $off + 4)
$h = [Math]::Abs([BitConverter]::ToInt32($b, $off + 8)) / 2
$bpp = [BitConverter]::ToUInt16($b, $off + 14)
if ($bpp -ne 32) { throw "Only 32bpp source icons supported (got $bpp)" }
$pix = $off + $hdr

$src = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
        # DIB rows are bottom-up
        $i = $pix + ((($h - 1 - $y) * $w) + $x) * 4
        $a = $b[$i + 3]
        $src.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($a, $b[$i + 2], $b[$i + 1], $b[$i]))
    }
}
"source artwork: ${w}x${h}"

# Background = source corner colour, so the emblem sits on its own white.
$edge = $src.GetPixel(0, 0)
if ($edge.A -lt 128) { $edge = [System.Drawing.Color]::White }
"background: R$($edge.R) G$($edge.G) B$($edge.B) A$($edge.A)"

# ---------- master square canvas, emblem fitted with a small margin ----------
$masterSize = 1024
$margin = 0.94                       # emblem occupies 94% of the canvas width
$master = New-Object System.Drawing.Bitmap($masterSize, $masterSize, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$mg = [System.Drawing.Graphics]::FromImage($master)
$mg.Clear($edge)
$mg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$mg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$mg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality

$drawW = [int]($masterSize * $margin)
$drawH = [int]($drawW * $h / $w)
$drawX = [int](($masterSize - $drawW) / 2)
$drawY = [int](($masterSize - $drawH) / 2)
$mg.DrawImage($src, $drawX, $drawY, $drawW, $drawH)
$mg.Dispose()

New-Item -ItemType Directory -Force -Path $PreviewDir | Out-Null

function Resize($image, $size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.DrawImage($image, 0, 0, $size, $size)
    $g.Dispose()
    return $bmp
}

function ToPngBytes($bitmap) {
    $ms = New-Object System.IO.MemoryStream
    $bitmap.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    return $ms.ToArray()
}

# ---------- PNG exports ----------
$pngSizes = @{ '16x16' = 16; '20x20' = 20; '24x24' = 24; '32x32' = 32; '40x40' = 40; '48x48' = 48; '64x64' = 64; '96x96' = 96; '128x128' = 128; '256x256' = 256; '512x512' = 512 }
foreach ($name in $pngSizes.Keys) {
    $size = $pngSizes[$name]
    $bmp = Resize $master $size
    $bmp.Save((Join-Path $PreviewDir "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
$master.Save((Join-Path $PreviewDir 'master-1024.png'), [System.Drawing.Imaging.ImageFormat]::Png)

# ---------- multi-size .ico (PNG-compressed entries, as Windows 10/11 expect) ----------
$icoSizes = @(16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
$images = @()
foreach ($size in $icoSizes) {
    $bmp = Resize $master $size
    $images += ,@($size, (ToPngBytes $bmp))
    $bmp.Dispose()
}

$ico = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ico)
$bw.Write([uint16]0)                # reserved
$bw.Write([uint16]1)                # type = icon
$bw.Write([uint16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $size = $img[0]; $bytes = $img[1]
    $dim = if ($size -ge 256) { 0 } else { $size }
    $bw.Write([byte]$dim)           # width
    $bw.Write([byte]$dim)           # height
    $bw.Write([byte]0)              # palette
    $bw.Write([byte]0)              # reserved
    $bw.Write([uint16]1)            # planes
    $bw.Write([uint16]32)           # bpp
    $bw.Write([uint32]$bytes.Length)
    $bw.Write([uint32]$offset)
    $offset += $bytes.Length
}
foreach ($img in $images) { $bw.Write([byte[]]$img[1]) }
$bw.Flush()
[IO.File]::WriteAllBytes($IcoOut, $ico.ToArray())
"wrote $IcoOut ($((Get-Item $IcoOut).Length) bytes, $($images.Count) sizes)"

# ---------- refresh the source tree icons ----------
if (Test-Path $IconsDir) {
    Copy-Item $IcoOut (Join-Path $IconsDir 'icon.ico') -Force
    $map = @{ '256x256' = 'icon.png'; '32x32' = '32x32.png'; '64x64' = '64x64.png'; '128x128' = '128x128.png' }
    foreach ($k in $map.Keys) {
        $srcPng = Join-Path $PreviewDir "$k.png"
        if (Test-Path $srcPng) { Copy-Item $srcPng (Join-Path $IconsDir $map[$k]) -Force }
    }
    # 128x128@2x is a 256px image
    Copy-Item (Join-Path $PreviewDir '256x256.png') (Join-Path $IconsDir '128x128@2x.png') -Force

    # Windows Store logos (square, various sizes)
    $store = @{ 30 = 'Square30x30Logo.png'; 44 = 'Square44x44Logo.png'; 71 = 'Square71x71Logo.png'; 89 = 'Square89x89Logo.png'; 107 = 'Square107x107Logo.png'; 142 = 'Square142x142Logo.png'; 150 = 'Square150x150Logo.png'; 284 = 'Square284x284Logo.png'; 310 = 'Square310x310Logo.png' }
    foreach ($s in $store.Keys) {
        $bmp = Resize $master ([int]$s)
        $bmp.Save((Join-Path $IconsDir $store[$s]), [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
    }
    $bmp = Resize $master 50
    $bmp.Save((Join-Path $IconsDir 'StoreLogo.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    "refreshed icons in $IconsDir"
}

# ---------- preview sheet (actual pixel sizes) ----------
$sheet = New-Object System.Drawing.Bitmap(420, 300, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$sg = [System.Drawing.Graphics]::FromImage($sheet)
$sg.Clear([System.Drawing.Color]::FromArgb(255, 32, 32, 32))
$sg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$sg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
$x = 10; $y = 10
foreach ($size in @(16, 24, 32, 48, 64, 128)) {
    $bmp = Resize $master $size
    $sg.DrawImage($bmp, $x, $y, $size, $size)
    $sg.DrawString("$size", (New-Object System.Drawing.Font('Segoe UI', 8)), [System.Drawing.Brushes]::White, $x, ($y + $size + 4))
    $x += $size + 12
    $bmp.Dispose()
}
$bmp = Resize $master 256
$sg.DrawImage($bmp, 150, 20, 256, 256)
$bmp.Dispose()
$sg.Dispose()
$sheet.Save((Join-Path $PreviewDir 'preview-sheet.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()
$master.Dispose()
$src.Dispose()
"done"

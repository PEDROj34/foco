# Gera o logo do Foco: um F minimalista, de traço fino, em tons neutros,
# com um pequeno ponto (o "foco") ao lado do pé da letra.
# Saidas (nesta pasta): logo.svg, logo.png (512 px) e foco.ico (16 a 256 px).
# Uso: powershell -ExecutionPolicy Bypass -File gerar-logo.ps1
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture

# ---- Cores (hex) ----
$bgHex  = '#1E1E1F'   # grafite
$bg2Hex = '#161617'   # grafite mais escuro (gradiente muito suave)
$fHex   = '#ECE8E1'   # marfim
$dotHex = '#A89C8A'   # areia / taupe

# ---- Geometria (tela de 256 x 256): retangulos x, y, largura, altura ----
$t = 20   # espessura do traco
$letter = @(
    @(92, 64,  $t, 128),   # haste
    @(92, 64,  76, $t),    # barra de cima
    @(92, 119, 56, $t)     # barra do meio (mais curta)
)
$dot = @(150, 182, 10)     # centro x, centro y, raio

function Hex($h) { [System.Drawing.ColorTranslator]::FromHtml($h) }

# ---- SVG ----
$rects = ($letter | ForEach-Object { '  <rect x="{0}" y="{1}" width="{2}" height="{3}" fill="{4}"/>' -f $_[0], $_[1], $_[2], $_[3], $fHex }) -join "`n"
$svg = @"
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="$bgHex"/><stop offset="1" stop-color="$bg2Hex"/>
    </linearGradient>
  </defs>
  <rect width="256" height="256" rx="56" fill="url(#bg)"/>
$rects
  <circle cx="$($dot[0])" cy="$($dot[1])" r="$($dot[2])" fill="$dotHex"/>
</svg>
"@
[IO.File]::WriteAllText((Join-Path $dir 'logo.svg'), $svg, (New-Object Text.UTF8Encoding $false))

# ---- PNG (GDI+) ----
function Render([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.ScaleTransform([single]($size / 256.0), [single]($size / 256.0))

    $r = 56; $d = 2 * $r
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(0, 0, $d, $d, 180, 90); $path.AddArc(256 - $d, 0, $d, $d, 270, 90)
    $path.AddArc(256 - $d, 256 - $d, $d, $d, 0, 90); $path.AddArc(0, 256 - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush ([System.Drawing.PointF]::new(0, 0)), ([System.Drawing.PointF]::new(0, 256)), (Hex $bgHex), (Hex $bg2Hex)
    $g.FillPath($bg, $path)

    $fb = New-Object System.Drawing.SolidBrush (Hex $fHex)
    foreach ($rc in $letter) { $g.FillRectangle($fb, [single]$rc[0], [single]$rc[1], [single]$rc[2], [single]$rc[3]) }
    $db = New-Object System.Drawing.SolidBrush (Hex $dotHex)
    $g.FillEllipse($db, [single]($dot[0] - $dot[2]), [single]($dot[1] - $dot[2]), [single](2 * $dot[2]), [single](2 * $dot[2]))
    $g.Dispose()
    $bmp
}

function PngBytes([int]$size) {
    $bmp = Render $size
    $ms = New-Object IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    , $ms.ToArray()
}

[IO.File]::WriteAllBytes((Join-Path $dir 'logo.png'), (PngBytes 512))

# ---- ICO com entradas PNG ----
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = @($sizes | ForEach-Object { , (PngBytes $_) })
$ms = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $ms
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]; $len = $images[$i].Length
    $b = if ($s -ge 256) { 0 } else { $s }
    $w.Write([byte]$b); $w.Write([byte]$b); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$len); $w.Write([uint32]$offset)
    $offset += $len
}
foreach ($img in $images) { $w.Write([byte[]]$img) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $dir 'foco.ico'), $ms.ToArray())
Write-Host "Logo gerado em $dir"

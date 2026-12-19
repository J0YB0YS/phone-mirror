Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot 'app\build'
function RR($g, $brush, $x, $y, $w, $h, $r) {
  $p = New-Object System.Drawing.Drawing2D.GraphicsPath
  $p.AddArc($x, $y, $r*2, $r*2, 180, 90); $p.AddArc($x+$w-$r*2, $y, $r*2, $r*2, 270, 90)
  $p.AddArc($x+$w-$r*2, $y+$h-$r*2, $r*2, $r*2, 0, 90); $p.AddArc($x, $y+$h-$r*2, $r*2, $r*2, 90, 90)
  $p.CloseFigure(); $g.FillPath($brush, $p); return $p
}
function Draw($size) {
  $bmp = New-Object System.Drawing.Bitmap $size, $size
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = 'AntiAlias'; $g.Clear([System.Drawing.Color]::Transparent)
  $k = $size / 256.0
  $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 0,0), (New-Object System.Drawing.Point $size,$size), ([System.Drawing.Color]::FromArgb(255,108,147,255)), ([System.Drawing.Color]::FromArgb(255,52,88,214))
  [void](RR $g $bg (8*$k) (8*$k) (240*$k) (240*$k) (56*$k))
  # monitor
  $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
  $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::White), (12*$k)
  $g.DrawRectangle($pen, [single](40*$k), [single](62*$k), [single](140*$k), [single](96*$k))
  $g.FillRectangle($white, [single](96*$k), [single](164*$k), [single](28*$k), [single](16*$k))
  $g.FillRectangle($white, [single](76*$k), [single](178*$k), [single](68*$k), [single](10*$k))
  # phone in front
  $dark = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255,52,88,214))
  [void](RR $g $dark (146*$k) (88*$k) (78*$k) (128*$k) (16*$k))
  [void](RR $g $white (156*$k) (98*$k) (58*$k) (108*$k) (10*$k))
  [void](RR $g $dark (166*$k) (110*$k) (38*$k) (74*$k) (4*$k))
  $g.FillEllipse($dark, [single](180*$k), [single](190*$k), [single](10*$k), [single](10*$k))
  $g.Dispose(); return $bmp
}
$big = Draw 256; $big.Save((Join-Path $out 'icon.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$sizes = 16, 24, 32, 48, 64, 128, 256
$pngs = foreach ($s in $sizes) { $b = Draw $s; $ms = New-Object IO.MemoryStream; $b.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); ,$ms.ToArray() }
$fs = [IO.File]::Create((Join-Path $out 'icon.ico')); $w = New-Object IO.BinaryWriter $fs
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $s = $sizes[$i]; $d = $pngs[$i]
  $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256)); $w.Write([byte]0); $w.Write([byte]0)
  $w.Write([UInt16]1); $w.Write([UInt16]32); $w.Write([UInt32]$d.Length); $w.Write([UInt32]$offset); $offset += $d.Length
}
foreach ($d in $pngs) { $w.Write($d) }
$w.Close(); "icon done"

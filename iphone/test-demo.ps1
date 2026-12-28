# Plays a made-up 60 fps "iPhone" picture through the real window (needs: cargo build --release --features pm-iphone/demo)
param([int]$Secs = 14, [string]$Extra = '')
$t = Join-Path $env:TEMP 'pm-iphone-test'
New-Item -ItemType Directory -Force $t | Out-Null
$clip = Join-Path $t 'clip_996x2160.h265'
if (-not (Test-Path $clip)) {
  ffmpeg -v error -y -f lavfi -i "testsrc2=size=996x2160:rate=60:duration=8" -vf "scale=out_range=full:out_color_matrix=bt709,format=yuvj420p" -c:v libx265 -preset veryfast -x265-params "bframes=0:keyint=600:repeat-headers=1:range=full:colorprim=bt709:transfer=bt709:colormatrix=bt709:log-level=error" -b:v 20M -f hevc $clip
}
$psi = New-Object Diagnostics.ProcessStartInfo
$psi.FileName = Join-Path $PSScriptRoot 'target\release\pm-iphone.exe'
$psi.Arguments = "--data `"$t`" --title `"iPhone test`" --demo `"$clip`" $Extra"
$psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
$p = [Diagnostics.Process]::Start($psi)
Start-Sleep -Seconds 4
Add-Type @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class Shot {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l,t,r,b; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
}
'@ -ReferencedAssemblies System.Drawing
[Shot]::SetProcessDPIAware() | Out-Null
function Snap($name) {
  $p.Refresh(); $h = $p.MainWindowHandle; $r = New-Object Shot+R
  [Shot]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.r - $r.l; $hh = $r.b - $r.t
  "$name window: $($r.l),$($r.t) ${w}x${hh}"
  if ($w -gt 0) {
    $b = New-Object Drawing.Bitmap $w, $hh; $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc()
    [Shot]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $b.Save((Join-Path $t "$name.png")); $g.Dispose(); $b.Dispose()
  }
}
Snap 'normal'
$c0 = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep -Seconds 5; $p.Refresh()
"cpu of one core: {0:N1}%  ram: {1:N0} MB private, {2:N0} MB working" -f (($p.TotalProcessorTime.TotalMilliseconds - $c0) / 50), ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB)
$p.StandardInput.WriteLine('borderless 1'); Start-Sleep -Milliseconds 700; Snap 'borderless'
$p.StandardInput.WriteLine('fullscreen 1'); Start-Sleep -Milliseconds 700; Snap 'full'
$p.StandardInput.WriteLine('fullscreen 0'); Start-Sleep -Milliseconds 500
$p.StandardInput.WriteLine('borderless 0'); Start-Sleep -Milliseconds 500; Snap 'back'
$p.StandardInput.WriteLine('stop'); Start-Sleep -Milliseconds 700; $p.Refresh(); "after stop, window: $($p.MainWindowHandle)"
$p.StandardInput.WriteLine('quit'); $p.WaitForExit(4000) | Out-Null; "exited: $($p.HasExited) code $($p.ExitCode)"
'--- events'; $p.StandardOutput.ReadToEnd()
'--- log'; Get-Content (Join-Path $t 'viewer.log')


# Starts the receiver like Phone Mirror does and checks that it answers on this PC (no iPhone needed)
param([string]$Dir = (Join-Path $PSScriptRoot '..\stage\iphone'))
$t = Join-Path $env:TEMP 'pm-iphone-recv'; New-Item -ItemType Directory -Force $t | Out-Null
$psi = New-Object Diagnostics.ProcessStartInfo
$psi.FileName = (Resolve-Path (Join-Path $Dir 'pm-iphone.exe')).Path; $psi.WorkingDirectory = Split-Path $psi.FileName
$psi.Arguments = "--data `"$t`" --name `"Phone Mirror Test`""
$psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
$p = [Diagnostics.Process]::Start($psi); Start-Sleep -Seconds 5
$b = Get-Process airplay-bridge -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$(Split-Path $psi.FileName)*" }
"receiver running: $([bool]$b)"
$tcp = Get-NetTCPConnection -OwningProcess $b.Id -State Listen -ErrorAction SilentlyContinue
"tcp ports: $(($tcp | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort)" }) -join ', ')"
"udp ports: $((Get-NetUDPEndpoint -OwningProcess $b.Id -ErrorAction SilentlyContinue | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort)" }) -join ', ')"
$port = ($tcp | Where-Object { $_.LocalAddress -in '0.0.0.0', '127.0.0.1' } | Select-Object -First 1).LocalPort
if ($port) {
  $c = New-Object Net.Sockets.TcpClient('127.0.0.1', $port); $s = $c.GetStream()
  $q = [Text.Encoding]::ASCII.GetBytes("GET /info RTSP/1.0`r`nCSeq: 0`r`nUser-Agent: AirPlay/870.14.1`r`n`r`n"); $s.Write($q, 0, $q.Length)
  Start-Sleep -Milliseconds 700; $buf = New-Object byte[] 4096; if ($s.DataAvailable) { $n = $s.Read($buf, 0, 4096); "answer $n bytes: " + ([Text.Encoding]::ASCII.GetString($buf, 0, [Math]::Min($n, 90)) -replace '[^\x20-\x7e]', ' ') } else { 'no answer' }
  $c.Close()
}
$b.Refresh(); $p.Refresh()
"idle memory: window {0:N0} MB, receiver {1:N0} MB" -f ($p.PrivateMemorySize64 / 1MB), ($b.PrivateMemorySize64 / 1MB)
$c0 = $p.TotalProcessorTime + $b.TotalProcessorTime; Start-Sleep 5; $p.Refresh(); $b.Refresh()
"idle cpu of one core: {0:N2}%" -f ((($p.TotalProcessorTime + $b.TotalProcessorTime) - $c0).TotalMilliseconds / 50)
$p.StandardInput.WriteLine('quit'); $p.WaitForExit(4000) | Out-Null
Start-Sleep -Milliseconds 700; "all closed: $($p.HasExited -and -not (Get-Process -Id $b.Id -ErrorAction SilentlyContinue))"
$p.StandardOutput.ReadToEnd()
'--- viewer.log'; Get-Content "$t\viewer.log"; '--- airplay.log'; Get-Content "$t\airplay.log" -Encoding UTF8 | Select-Object -First 25

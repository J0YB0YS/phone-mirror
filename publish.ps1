# Builds Phone Mirror (Rust), the installer, the virtual camera part,
# and publishes everything to pm.readkuru.com so every installed copy updates itself.
#   -NoDeploy : build only
param([switch]$NoDeploy, [switch]$SkipVcam)
$ErrorActionPreference = 'Continue'
$proj  = $PSScriptRoot
$tauri = Join-Path $proj 'tauri'
$stage = Join-Path $proj 'stage'
$site  = Join-Path $proj 'update-site'
$pub   = Join-Path $site 'public'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$ver = ((Get-Content -Raw (Join-Path $tauri 'tauri.conf.json')) | ConvertFrom-Json).version

# 0. never ship a window with broken script (it shows up black)
foreach ($js in Get-ChildItem (Join-Path $tauri 'ui') -Filter *.js) {
  node --check $js.FullName 2>&1 | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "script error in $($js.Name)" }
}

# 1. the app
Push-Location $tauri
cargo build --release 2>&1 | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "app build failed" }
Pop-Location
New-Item -ItemType Directory -Force $stage | Out-Null
Get-Process "Phone Mirror" -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$stage*" } | Stop-Process -Force
Copy-Item -Force (Join-Path $tauri 'target\release\phone-mirror.exe') (Join-Path $stage 'Phone Mirror.exe')
if (-not (Test-Path (Join-Path $stage 'scrcpy\scrcpy.exe'))) { Copy-Item -Recurse -Force (Join-Path $proj 'app\scrcpy') (Join-Path $stage 'scrcpy') }

# 1b. the iPhone part (separate GPLv3 program, see iphone\README.md). Its receiver is built with MSYS2 (iphone\build-bridge.sh)
$ios = Join-Path $proj 'iphone'
Push-Location $ios
cargo build --release 2>&1 | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "iPhone part build failed" }
Pop-Location
if (-not (Test-Path (Join-Path $ios 'out\airplay-bridge.exe'))) { throw "build the receiver first: iphone\build-bridge.sh" }
$sios = Join-Path $stage 'iphone'
Get-Process pm-iphone, airplay-bridge -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$stage*" } | Stop-Process -Force
New-Item -ItemType Directory -Force $sios | Out-Null
Copy-Item -Force (Join-Path $ios 'target\release\pm-iphone.exe'), (Join-Path $ios 'out\*'), (Join-Path $ios 'LICENSE'), (Join-Path $ios 'README.md') $sios

# 2. installer
$iscc = Join-Path $env:LOCALAPPDATA 'KURU-build\InnoSetup\ISCC.exe'
Push-Location $tauri
& $iscc /Q "/DAppVer=$ver" installer.iss
if ($LASTEXITCODE -ne 0) { throw "installer build failed" }
Pop-Location
$setup = Join-Path $proj 'dist\PhoneMirror-Setup.exe'

# 3. the virtual camera part, split in pieces under 24 MB (Cloudflare's limit per file is 25 MB)
New-Item -ItemType Directory -Force $pub | Out-Null
$vjson = Join-Path $pub 'latest.json'
$old = if (Test-Path $vjson) { Get-Content -Raw $vjson | ConvertFrom-Json } else { $null }
$vcam = $old.vcam
if (-not $SkipVcam) {
  $vdir = Join-Path $proj 'vcam'
  Push-Location $vdir
  & .venv\Scripts\python.exe -m PyInstaller --noconfirm --clean --onedir --name vcam --exclude-module cv2 --exclude-module tkinter vcam.py 2>&1 | Select-Object -Last 1
  Pop-Location
  $vzip = Join-Path $env:TEMP 'vcam.zip'
  if (Test-Path $vzip) { Remove-Item -Force $vzip }
  Compress-Archive -Path (Join-Path $vdir 'dist\vcam\*') -DestinationPath $vzip -CompressionLevel Optimal
  $bytes = [IO.File]::ReadAllBytes($vzip)
  $vver = (Get-Date -Format 'yyyyMMddHHmm')
  Get-ChildItem $pub -Filter 'vcam-*' -ErrorAction SilentlyContinue | Remove-Item -Force
  $parts = @(); $chunk = 24MB; $i = 0
  for ($o = 0; $o -lt $bytes.Length; $o += $chunk) {
    $n = [Math]::Min($chunk, $bytes.Length - $o)
    $name = "vcam-$vver.part$i"
    [IO.File]::WriteAllBytes((Join-Path $pub $name), $bytes[$o..($o + $n - 1)])
    $parts += $name; $i++
  }
  $vcam = [ordered]@{ version = $vver; parts = $parts; sha256 = (Get-FileHash -Algorithm SHA256 $vzip).Hash.ToLower() }
}

# 4. the app update + latest.json
Get-ChildItem $pub -Filter 'PhoneMirror-Setup-*.exe' -ErrorAction SilentlyContinue | Remove-Item -Force
$sname = "PhoneMirror-Setup-$ver.exe"
Copy-Item -Force $setup (Join-Path $pub $sname)
if ((Get-Item $setup).Length -gt 25MB) { throw "installer is too big for Cloudflare" }
[ordered]@{ version = $ver; setup = $sname; sha256 = (Get-FileHash -Algorithm SHA256 $setup).Hash.ToLower(); vcam = $vcam } | ConvertTo-Json -Depth 5 | Set-Content -Encoding ASCII $vjson
"setup {0:N1} MB" -f ((Get-Item $setup).Length / 1MB)

# 5. sign latest.json. The app ignores any update whose latest.sig doesn't match the public key built into it.
#    The private key is encrypted with this Windows account (DPAPI) and never leaves this PC.
$signer = Join-Path $tauri 'target\release\sign-update.exe'
$keyFile = Join-Path $proj '..\Phone Mirror Signing\update-key.dpapi'
if (-not (Test-Path $keyFile)) { throw "signing key not found: $keyFile" }
Add-Type -AssemblyName System.Security
$seed = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($keyFile), $null, 'CurrentUser')
$sig = (-join ($seed | ForEach-Object { $_.ToString('x2') })) | & $signer sign $vjson
[Array]::Clear($seed, 0, $seed.Length)
if ($LASTEXITCODE -ne 0 -or -not $sig) { throw "signing failed" }
$sigFile = Join-Path $pub 'latest.sig'
Set-Content -NoNewline -Encoding ASCII $sigFile $sig.Trim()
& $signer verify $vjson $sigFile | Out-Null
if ($LASTEXITCODE -ne 0) { throw "signature check failed" }
"signed latest.json"

if ($NoDeploy) { "BUILT $ver (not published)"; exit 0 }
# wrangler: $env:WRANGLER if set, else the copy inside the KURU project next to this folder, else npx
$wr = $env:WRANGLER
if (-not $wr) {
  foreach ($k in @((Join-Path $proj '..\KURU\kuru\node_modules\.bin\wrangler.cmd'),
                   (Join-Path ([Environment]::GetFolderPath('Desktop')) 'KURU\kuru\node_modules\.bin\wrangler.cmd'))) {
    if (Test-Path $k) { $wr = $k; break }
  }
}
Push-Location $site
if ($wr) { & $wr deploy 2>&1 | Select-Object -Last 8 } else { & npx --yes wrangler deploy 2>&1 | Select-Object -Last 8 }
$code = $LASTEXITCODE
Pop-Location
if ($code -ne 0) { throw "publishing failed" }
"PUBLISHED $ver"

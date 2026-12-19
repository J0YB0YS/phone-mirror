<h1 align="center">Phone Mirror</h1>

<p align="center">
  <b>See and control your Android phone on your Windows PC — and use its camera as a webcam.</b><br>
  A small, fast Windows app built in Rust on top of <a href="https://github.com/Genymobile/scrcpy">scrcpy</a>.
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Download" src="https://img.shields.io/badge/Download-Windows%20installer-4F7CFF?style=for-the-badge&logo=windows"></a>
</p>

<p align="center">
  <img alt="Windows 10/11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6">
  <img alt="Android" src="https://img.shields.io/badge/Android-5.0%2B-3DDC84">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Tauri%202-DEA584">
  <img alt="License" src="https://img.shields.io/badge/License-MIT-blue">
</p>

<p align="center">
  <img src="docs/screen.png" alt="Phone Mirror showing a Galaxy S24 Ultra" width="760">
</p>

## What it does

Plug your phone in with a USB cable (or connect over Wi‑Fi) and its screen opens in a window on your PC.
You use it with your mouse and keyboard, hear its sound on your PC, and switch to **Camera mode** to
turn the phone's camera into a webcam for Discord, Zoom, Teams or OBS.

Nothing has to be installed on the phone — it only needs **USB debugging** turned on once.

## Features

**Screen**
- Mirror and control the phone with mouse and keyboard, over USB or Wi‑Fi
- Sound on the computer, on the phone, or both
- Picture quality: original, 1920 or 1280, at 60 or 120 fps, with optional H.265 for a sharper picture
- Keep the phone's own screen black while mirroring, keep it from locking, or turn it off when you close
- View‑only mode, always on top, full screen and borderless window
- Settings apply instantly while the phone is showing

**Camera**
- Show only the phone's camera (back or selfie), not its screen
- Pick the lens (0.6x, 1x, 2x, 3x, 5x, 10x … whatever the phone has), rotate, mirror, flash light
- Highest quality the phone offers by default (16:9)
- **Virtual camera**: send the camera straight into Discord, Zoom, Teams and other apps, with no preview window
  (uses the free *OBS Virtual Camera* driver)

**Everyday use**
- Remembers your phones by name, notices new ones and asks if you want to save them
- Shows a notification when a phone connects and can start showing it automatically
- Waits quietly next to the Windows clock and can start with Windows
- English and Persian interface
- Updates itself in the background

<p align="center">
  <img src="docs/camera.png" alt="Camera mode with lens, rotation and mirror options" width="760">
</p>

## Install

1. Download **PhoneMirror-Setup.exe** from the [latest release](../../releases/latest) and run it.
   It installs for your user only — no admin rights needed.
2. On the phone, turn on **Developer options → USB debugging**
   (Settings → About phone → Software information → tap *Build number* 7 times).
3. Connect the phone with a USB cable and tap **Allow** on the phone when it asks.
4. Phone Mirror shows a notification — click it, save the phone, and press **Show**.

> **Windows SmartScreen:** the installer is not code‑signed yet, so Windows may say it "protected your PC".
> Click **More info → Run anyway**.

**Virtual camera (optional):** install [OBS Studio](https://obsproject.com) once (it provides the virtual
camera driver). Phone Mirror downloads its small camera helper the first time you turn the virtual camera on.

## Requirements

| | |
|---|---|
| PC | Windows 10 or 11 (64‑bit) |
| Phone | Android 5.0 or newer for the screen, **Android 12 or newer** for Camera mode |
| Connection | USB cable, or the same Wi‑Fi network (Android 11+ wireless debugging) |

Tested with Samsung Galaxy S24 Ultra and Galaxy Z Fold7. iPhone is not supported.

## How it works

```
 Phone ──USB / Wi‑Fi (adb)──► scrcpy ──► window on your PC
   │                                       ▲
   └── camera ──► vcam helper ──► OBS Virtual Camera ──► Discord / Zoom / Teams
```

- **`tauri/`** – the app itself (Rust + Tauri 2). It watches `adb` for phones, starts and stops `scrcpy`
  with the right options, applies settings live, and handles the tray icon, notifications and updates.
  The window (`tauri/ui/`) is plain HTML/CSS/JS with no framework.
- **`vcam/`** – a small Python helper that receives the phone camera's video from scrcpy's server,
  decodes it on the GPU and feeds it to the OBS Virtual Camera. It is downloaded only when someone turns
  the virtual camera on, to keep the installer small.
- **`update-site/`** – a static Cloudflare site that hosts `latest.json` and the installer.
  The app checks it, downloads the new installer, and **verifies its SHA‑256 hash** before running it.

Your phone's screen and camera never leave your computer — the app only goes online to check for updates.

## Build from source

You need [Rust](https://rustup.rs), [Inno Setup 6](https://jrsoftware.org/isinfo.php) and
the Windows build of [scrcpy](https://github.com/Genymobile/scrcpy/releases) (tested with 5.0.1).

```powershell
git clone <this repository>
cd phone-mirror

# put the files from scrcpy-win64-vX.Y.Z.zip into app\scrcpy\
cargo build --release --manifest-path tauri\Cargo.toml

# app + installer (+ optional upload to your own update site)
.\publish.ps1 -NoDeploy
```

To build the virtual camera helper:

```powershell
cd vcam
python -m venv .venv
.venv\Scripts\pip install -r requirements.txt
.venv\Scripts\pyinstaller vcam.spec
```

## Project layout

```
tauri/          Rust app (src/main.rs, src/win.rs) and its window (ui/)
vcam/           virtual camera helper (Python)
update-site/    Cloudflare config for the update server
publish.ps1     builds the app, installer and camera helper, then publishes an update
make-icon.ps1   draws the app icon
docs/           screenshots
```

## Credits

- [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile — screen and camera streaming (Apache 2.0)
- [Tauri](https://tauri.app) — app framework
- [PyAV](https://github.com/PyAV-Org/PyAV) and [pyvirtualcam](https://github.com/letmaik/pyvirtualcam) — camera helper
- [Vazirmatn](https://github.com/rastikerdar/vazirmatn) font — SIL Open Font License

## License

Phone Mirror is released under the [MIT License](LICENSE).
The camera helper in `vcam/` is under the GPL‑2.0‑or‑later because it uses pyvirtualcam — see [vcam/LICENSE](vcam/LICENSE).

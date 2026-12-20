<h1 align="center">Phone Mirror</h1>

<p align="center">
  Your Android phone on your Windows PC. Use it with your mouse and keyboard, or turn its camera into a webcam.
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

Plug your phone in with a USB cable (or connect over Wi-Fi) and its screen opens in a window on your PC. You can tap, type and scroll with your mouse and keyboard and hear the phone's sound on your PC. Nothing gets installed on the phone. You just turn on USB debugging once.

It's a small Rust app built on top of [scrcpy](https://github.com/Genymobile/scrcpy), so it stays light on RAM and CPU.

## Features

- Mirror and control your phone over USB or Wi-Fi
- Phone sound on the PC, on the phone, or both
- Original, 1920 or 1280 quality at 60 or 120 fps, with optional H.265 for a sharper picture
- Keep the phone's screen black while you use it, stop it from locking, or turn it off when you close the window
- View-only mode, always on top, full screen, borderless window
- Settings apply right away, even while the phone is showing
- Camera mode with any lens the phone has (0.6x to 10x), back or selfie, rotate, mirror and flash
- Virtual camera for Discord, Zoom and Teams with no preview window (needs the free OBS Studio)
- Remembers your phones, notifies you when one connects and can show it automatically
- Sits next to the Windows clock and can start with Windows
- English and Persian interface
- Updates itself in the background

<p align="center">
  <img src="docs/camera.png" alt="Camera mode with lens, rotation and mirror options" width="760">
</p>

## Install

1. Download `PhoneMirror-Setup.exe` from the [latest release](../../releases/latest) and run it. It installs for your user only, so no admin rights are needed.
2. On the phone, turn on USB debugging: Settings > About phone > Software information, tap Build number 7 times, then Developer options > USB debugging.
3. Plug the phone in and tap Allow when it asks.
4. Click the notification, save the phone and press Show.

The installer isn't code-signed yet, so Windows SmartScreen might warn you. Click More info, then Run anyway.

For the virtual camera, install [OBS Studio](https://obsproject.com) once. Phone Mirror grabs its camera helper the first time you turn it on.

## Requirements

- Windows 10 or 11 (64-bit)
- Android 5.0 or newer, and Android 12 or newer for Camera mode
- A USB cable, or the same Wi-Fi network (Android 11+)

Tested on a Galaxy S24 Ultra and a Galaxy Z Fold7. iPhone isn't supported.

## How it works

```
Phone --USB / Wi-Fi (adb)--> scrcpy --> window on your PC
  |
  +-- camera --> vcam helper --> OBS Virtual Camera --> Discord / Zoom / Teams
```

`tauri/` is the app itself, written in Rust with Tauri 2. It watches adb for phones, runs scrcpy with your settings and handles the tray icon, notifications and updates. The window in `tauri/ui/` is plain HTML, CSS and JS.

`vcam/` is a small Python helper that decodes the phone camera's video on the GPU and sends it to the OBS Virtual Camera. It's only downloaded when someone turns the virtual camera on, which keeps the installer small.

`update-site/` is a static Cloudflare site with `latest.json` and the installer. Every `latest.json` is signed with an Ed25519 key that only exists on the developer's PC, and the app has the public key built in. If the signature or the SHA-256 hash of a download doesn't match, the update is ignored, so even someone who took over the update site couldn't push their own files.

Your screen and camera stay on your computer. The app only goes online to check for updates.

## Build from source

You'll need [Rust](https://rustup.rs), [Inno Setup 6](https://jrsoftware.org/isinfo.php) and the Windows build of [scrcpy](https://github.com/Genymobile/scrcpy/releases) (tested with 5.0.1).

```powershell
git clone https://github.com/J0YB0YS/phone-mirror
cd phone-mirror

# extract scrcpy-win64-vX.Y.Z.zip into app\scrcpy\
cargo build --release --manifest-path tauri\Cargo.toml

# app + installer, without publishing an update
.\publish.ps1 -NoDeploy
```

Camera helper:

```powershell
cd vcam
python -m venv .venv
.venv\Scripts\pip install -r requirements.txt
.venv\Scripts\pyinstaller vcam.spec
```

## Credits

- [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile (Apache 2.0)
- [Tauri](https://tauri.app)
- [PyAV](https://github.com/PyAV-Org/PyAV) and [pyvirtualcam](https://github.com/letmaik/pyvirtualcam)
- [Vazirmatn](https://github.com/rastikerdar/vazirmatn) font (SIL Open Font License)

## License

[MIT](LICENSE). The camera helper in `vcam/` is GPL-2.0-or-later because it uses pyvirtualcam, see [vcam/LICENSE](vcam/LICENSE).

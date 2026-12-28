# Phone Mirror: iPhone part

Shows an iPhone or iPad screen on Windows. It works with the Screen Mirroring button that is already on the iPhone, over a USB cable or Wi-Fi. Nothing gets installed on the iPhone.

This folder is its own program with its own licence: **GPL-3.0-or-later** (see `LICENSE`). Phone Mirror itself (MIT) only starts it and talks to it through pipes. The source is at https://github.com/J0YB0YS/phone-mirror/tree/main/iphone

## What's in here

| Folder | What it does |
| --- | --- |
| `viewer` | `pm-iphone.exe`: the window. Decodes on the graphics card (Media Foundation, Direct3D 11) and plays the sound |
| `bridge` | `airplay-bridge.exe`: receives AirPlay and hands picture and sound to the viewer |
| `crates` | Video decoder, sound output and the connection to the bridge |

## Building

1. Install [MSYS2](https://www.msys2.org) and run `build-bridge.sh <this folder>` in its UCRT64 shell. UxPlay is taken at the commit in `bridge/uxplay-commit.txt`, FFmpeg (sound decoders only) at the tag in `bridge/ffmpeg-mini.sh`.
2. `cargo build --release`

## Security

- A PIN is needed the first time a device connects. Wrong guesses lead to a growing pause.
- The firewall rule only covers this one program and only devices on the local network.

## Credits

- [UxPlay](https://github.com/FDH2/UxPlay) (GPL-3.0): the AirPlay protocol
- [SynqX](https://github.com/eeemyn/SynqX) by eeemyn (GPL-3.0-or-later): `bridge` and `crates` are taken from version 2.1.0. Changes here: the folder structure and build script, and the unused PIN test script was left out. `viewer` is new.
- [FFmpeg](https://ffmpeg.org) (LGPL-2.1), [OpenSSL](https://openssl.org) (Apache-2.0), [libplist](https://github.com/libimobiledevice/libplist) (LGPL-2.1), mingw-w64 winpthreads (MIT)

iPhone, iPad and AirPlay are trademarks of Apple Inc. This project is not connected to Apple.

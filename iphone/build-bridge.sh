#!/usr/bin/env bash
# Builds airplay-bridge.exe (the AirPlay receiver, GPLv3) with MSYS2 UCRT64.
# UxPlay is taken at the exact commit in bridge/uxplay-commit.txt.
set -e
here="$1"
pacman -S --needed --noconfirm git make diffutils mingw-w64-ucrt-x86_64-{gcc,cmake,ninja,pkgconf,openssl,libplist} >/dev/null 2>&1
cd "$HOME"
[ -d UxPlay ] || git clone -q https://github.com/FDH2/UxPlay.git UxPlay
git -C UxPlay checkout -q "$(tr -d '\r\n ' < "$here/bridge/uxplay-commit.txt")"
[ -f "$HOME/ffmpeg-mini/lib/libavcodec.a" ] || { tr -d '\r' < "$here/bridge/ffmpeg-mini.sh" > /tmp/ffmini.sh; bash /tmp/ffmini.sh; }
# build outside the project folder (its name has a space)
rm -rf "$HOME/pm-bridge"; cp -r "$here/bridge" "$HOME/pm-bridge"
cd "$HOME/pm-bridge"
cmake -G Ninja -B build -DCMAKE_BUILD_TYPE=Release -DUXPLAY_DIR="$(cygpath -m "$HOME/UxPlay")" -DFFMPEG_MINI="$(cygpath -m "$HOME/ffmpeg-mini")" 2>&1 | tail -15
ninja -C build -j 12 2>&1 | tail -25
out="$here/out"; mkdir -p "$out"
cp -f build/airplay-bridge.exe "$out/"
strip "$out/airplay-bridge.exe"
# the few DLLs it needs, found recursively
queue=("$out/airplay-bridge.exe"); declare -A seen
while [ ${#queue[@]} -gt 0 ]; do
  f="${queue[0]}"; queue=("${queue[@]:1}")
  for dll in $(objdump -p "$f" | awk '/DLL Name:/ {print $3}'); do
    k="${dll,,}"; [ -n "${seen[$k]}" ] && continue; seen[$k]=1
    if [ -f "/ucrt64/bin/$dll" ]; then cp -f "/ucrt64/bin/$dll" "$out/"; queue+=("/ucrt64/bin/$dll"); fi
  done
done
ls -la "$out"
echo BRIDGE_DONE

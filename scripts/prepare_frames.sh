#!/usr/bin/env bash
# Converts a folder of pictures into film frames for the SD card.
# The ESP32-P4 JPEG decoder accepts baseline JPEG only (no progressive). Chroma is 4:2:0: a
# 640x360 frame in 4:2:2 timed out in the decoder (ESP-IDF v5.5.6, 2026-12-07), 4:2:0 decodes in
# about 4 ms. The decoder pads 4:2:0 to 368 lines; the firmware copies the first 360.
# MODE=fit (default): each picture is scaled to fit inside 640x360, with black bars. Nothing is
#   lost: filmstrip frames are 4:3 and have captions at the edges.
# MODE=fill: each picture is scaled to cover 640x360 and cropped to it. No bars, edges are lost.
# Output names are 0001.jpg, 0002.jpg, ... in the sort order of the input names: FAT on the board
# uses 8.3 names.
#
# Usage: prepare_frames.sh <input dir> <output dir>
#   The output dir name must be 1-8 characters [A-Za-z0-9_]. It must not exist or be empty.
#   Q=2..31 sets the JPEG quality (lower is better, default 3). MODE=fit|fill, see above.
# Example: scripts/prepare_frames.sh ~/Pictures/hedgehog /Volumes/FILMOSKOP/films/hedgehog
set -euo pipefail

WIDTH=640
HEIGHT=360
Q="${Q:-3}"
MODE="${MODE:-fit}"
MAX_FRAMES=9999

die() { echo "prepare_frames: $*" >&2; exit 1; }

[[ $# -eq 2 ]] || { echo "usage: $0 <input dir> <output dir>" >&2; exit 2; }
IN="$1"
OUT="$2"

command -v ffmpeg >/dev/null || die "ffmpeg not found. Install it: brew install ffmpeg"
command -v ffprobe >/dev/null || die "ffprobe not found. Install it: brew install ffmpeg"
[[ -d "$IN" ]] || die "input dir $IN does not exist"
[[ "$Q" =~ ^[0-9]+$ ]] && (( Q >= 2 && Q <= 31 )) || die "Q=$Q: use 2..31"
case "$MODE" in
    # Even sizes and offsets: 4:2:0 chroma has one sample per 2x2 pixels.
    fit) VF="scale=${WIDTH}:${HEIGHT}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=${WIDTH}:${HEIGHT}:(ow-iw)/2:(oh-ih)/2:black" ;;
    fill) VF="scale=${WIDTH}:${HEIGHT}:force_original_aspect_ratio=increase,crop=${WIDTH}:${HEIGHT}" ;;
    *) die "MODE=$MODE: use fit or fill" ;;
esac

name="$(basename "$OUT")"
[[ "$name" =~ ^[A-Za-z0-9_]{1,8}$ ]] || die "output dir name '$name': use 1-8 characters [A-Za-z0-9_] (FAT 8.3 names)"
if [[ -e "$OUT" ]]; then
    [[ -d "$OUT" ]] || die "$OUT exists and is not a dir"
    [[ -z "$(ls -A "$OUT")" ]] || die "$OUT is not empty; use a new dir"
fi

inputs=()
while IFS= read -r -d '' f; do
    inputs+=("$f")
done < <(find "$IN" -maxdepth 1 -type f \
    \( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' -o -iname '*.webp' -o -iname '*.heic' -o -iname '*.tif' -o -iname '*.tiff' -o -iname '*.bmp' \) \
    ! -name '._*' -print0 | sort -z)
(( ${#inputs[@]} > 0 )) || die "no pictures in $IN (jpg, jpeg, png, webp, heic, tif, bmp)"
(( ${#inputs[@]} <= MAX_FRAMES )) || die "${#inputs[@]} pictures: at most $MAX_FRAMES"

mkdir -p "$OUT"
n=0
for src in "${inputs[@]}"; do
    n=$((n + 1))
    dst="$OUT/$(printf '%04d' "$n").jpg"
    ffmpeg -nostdin -v error -y -i "$src" \
        -vf "$VF" \
        -frames:v 1 -pix_fmt yuvj420p -q:v "$Q" "$dst" \
        || die "ffmpeg failed on $src"
    # Check what the decoder on the board needs: size, chroma, baseline.
    info="$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height,pix_fmt,profile -of csv=p=0 "$dst")"
    [[ "$info" == "Baseline,${WIDTH},${HEIGHT},yuvj420p" ]] || die "$dst is '$info', want 'Baseline,${WIDTH},${HEIGHT},yuvj420p'"
    echo "$(basename "$dst") <- $src"
done
echo "prepare_frames: $n frames in $OUT"

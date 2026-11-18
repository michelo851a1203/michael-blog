#!/usr/bin/env bash
# Regenerates avatar / icon / Open Graph images into ../static. Requires ImageMagick 7.
set -euo pipefail
cd "$(dirname "$0")"
SRC=assets/avatar-source.jpg
OUT=../static
FONT="${OG_FONT:-/System/Library/Fonts/STHeiti Medium.ttc}"
mkdir -p "$OUT"
for s in 96 192 384; do
  magick "$SRC" -resize ${s}x${s} -strip -quality 82 "$OUT/avatar-$s.webp"
  magick "$SRC" -resize ${s}x${s} -strip -quality 60 "$OUT/avatar-$s.avif"
done
magick "$SRC" -resize 192x192 -strip -quality 82 -interlace Plane "$OUT/avatar-192.jpg"
# Icons (padded on white so the outline is not clipped by maskable crops)
magick "$SRC" -resize 32x32 -strip "$OUT/favicon-32.png"
magick "$SRC" -resize 180x180 -strip "$OUT/apple-touch-icon.png"
magick "$SRC" -resize 192x192 -strip "$OUT/icon-192.png"
magick "$SRC" -resize 512x512 -strip "$OUT/icon-512.png"
magick "$SRC" -define icon:auto-resize=48,32,16 "$OUT/favicon.ico"
# Open Graph card 1200x630: sunset gradient, avatar and title
DASHES=""
for i in 0 1 2 3 4 5 6 7; do y=$((498 + i*16)); w=$((120 - i*12)); DASHES="$DASHES rectangle $((960-w)),$y $((960+w)),$((y+5))"; done
magick -size 1200x630 gradient:'#8ec9f2-#f29bc0' \
  \( -size 1400x1400 radial-gradient:'#ffe08acc-#ffe08a00' \) -geometry +260-230 -composite \
  -fill '#ffd36b' -draw 'circle 960,470 960,375' \
  -fill '#4d5fbf' -draw 'rectangle 0,470 1200,630' -fill '#f2a6b8' -draw 'rectangle 0,470 1200,482' \
  -fill '#ffd36b' -draw "$DASHES" \
  \( "$SRC" -resize 300x300 \( +clone -alpha extract -fill black -colorize 100 -fill white -draw 'circle 150,150 150,2' \) -alpha off -compose CopyOpacity -composite \) -geometry +80+120 -compose over -composite \
  -font "$FONT" -fill '#1f1a2e' -pointsize 64 -annotate +420+250 '蘋果章魚 MichaelHo' \
  -pointsize 64 -annotate +420+340 '的技術手記' \
  -pointsize 30 -fill '#2e2540' -annotate +420+410 'Rust / 雲端 / 前端 / 實戰筆記' \
  -strip -quality 86 -interlace Plane "$OUT/og-default.jpg"
ls -la "$OUT"

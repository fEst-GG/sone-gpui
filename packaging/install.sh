#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
dest=${DESTDIR:-}
prefix=${PREFIX:-/usr}
binary=${SONE_BINARY:-$root/target/release/sone-gpui}
app_id=io.github.fEst-GG.sone

install -Dm755 "$binary" "$dest$prefix/bin/sone-gpui"
install -Dm644 "$root/data/$app_id.desktop" "$dest$prefix/share/applications/$app_id.desktop"
install -Dm644 "$root/data/$app_id.metainfo.xml" "$dest$prefix/share/metainfo/$app_id.metainfo.xml"
for icon in "$root"/data/icons/hicolor/*/apps/$app_id.png; do
    size=$(basename "$(dirname "$(dirname "$icon")")")
    install -Dm644 "$icon" "$dest$prefix/share/icons/hicolor/$size/apps/$app_id.png"
done

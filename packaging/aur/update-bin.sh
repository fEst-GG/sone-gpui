#!/bin/sh
set -eu

version=${1:?usage: update-bin.sh VERSION}
dir=$(cd "$(dirname "$0")/sone-native-bin" && pwd)
base=https://github.com/fEst-GG/sone-gpui/releases/download/v$version

sums=$(curl -fsSL "$base/SHA256SUMS")

find_checksum() {
    asset=sone-gpui-$version-$1-arch.tar.gz
    sum=$(echo "$sums" | awk -v asset="$asset" '$2 == asset { print $1 }')
    [ -n "$sum" ] || { echo "no checksum for $asset" >&2; exit 1; }
    echo "$sum"
}

sum_x86_64=$(find_checksum x86_64)
sum_aarch64=$(find_checksum aarch64)
sed -i "s/^pkgver=.*/pkgver=$version/; s/^pkgrel=.*/pkgrel=1/; s/^sha256sums_x86_64=.*/sha256sums_x86_64=('$sum_x86_64')/; s/^sha256sums_aarch64=.*/sha256sums_aarch64=('$sum_aarch64')/" "$dir/PKGBUILD"
(cd "$dir" && makepkg --printsrcinfo > .SRCINFO)

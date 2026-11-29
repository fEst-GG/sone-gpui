#!/bin/sh
set -eu

version=${1:?usage: update-bin.sh VERSION}
dir=$(cd "$(dirname "$0")/sone-native-bin" && pwd)
asset=sone-gpui-$version-x86_64-arch.tar.gz
base=https://github.com/fEst-GG/sone-gpui/releases/download/v$version

sum=$(curl -fsSL "$base/SHA256SUMS" | awk -v asset="$asset" '$2 == asset { print $1 }')
[ -n "$sum" ] || { echo "no checksum for $asset" >&2; exit 1; }

sed -i "s/^pkgver=.*/pkgver=$version/; s/^pkgrel=.*/pkgrel=1/; s/^sha256sums=.*/sha256sums=('$sum')/" "$dir/PKGBUILD"
(cd "$dir" && makepkg --printsrcinfo > .SRCINFO)

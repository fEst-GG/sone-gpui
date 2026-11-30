#!/bin/sh
set -eu

# Runs as root in an Arch Linux container with the repository as the working directory.
cd "$(dirname "$0")/../.."

# The archlinux image ships with the space check and the download sandbox off; the Arch Linux ARM root filesystem does not.
sed -i -e 's/^CheckSpace/#CheckSpace/' -e '/^\[options\]/a DisableSandbox' /etc/pacman.conf

pacman -Syu --noconfirm --needed \
    base-devel git rust pkgconf \
    alsa-lib dbus openssl fontconfig freetype2 \
    libxkbcommon libxkbcommon-x11 libxcb wayland vulkan-icd-loader \
    gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav \
    appstream desktop-file-utils

packaging/validate.sh

version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/sone-gpui/Cargo.toml | head -n 1)
pkgver=$(sed -n 's/^pkgver=//p' packaging/aur/sone-native-bin/PKGBUILD)
if [ "$pkgver" != "$version" ]; then
    echo "PKGBUILD pkgver $pkgver does not match version $version" >&2
    exit 1
fi

cargo build --release --locked -p sone-gpui

tarball=sone-gpui-$version-$(uname -m)-arch.tar.gz
rm -rf stage dist
mkdir -p stage dist
DESTDIR=$PWD/stage packaging/install.sh
cp LICENSE stage/LICENSE
tar -czf "dist/$tarball" -C stage usr LICENSE

useradd -m builder
install -d -o builder -g builder /home/builder/pkg
cp packaging/aur/sone-native-bin/PKGBUILD "dist/$tarball" /home/builder/pkg/
chown -R builder: /home/builder/pkg
# makepkg refuses to run as root; --nodeps because runtime dependencies are not installed here
# Arch Linux ARM's makepkg.conf picks a different package extension
su builder -c 'cd ~/pkg && PKGEXT=.pkg.tar.zst makepkg --nodeps --noconfirm'
cp /home/builder/pkg/*.pkg.tar.zst dist/

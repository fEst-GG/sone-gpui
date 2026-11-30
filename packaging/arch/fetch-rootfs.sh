#!/bin/sh
set -eu

# Arch Linux ARM Build System, https://archlinuxarm.org/about/downloads
fingerprint=68B3537F39A313B3E574D06777193F152BDBE6A6
rootfs=ArchLinuxARM-aarch64-latest.tar.gz

dir=${1:?usage: fetch-rootfs.sh DIR}
mkdir -p "$dir"
export GNUPGHOME=$dir/gnupg
mkdir -m 700 -p "$GNUPGHOME"

curl -fsSL --retry 3 -o "$dir/$rootfs" "http://os.archlinuxarm.org/os/$rootfs"
curl -fsSL --retry 3 -o "$dir/$rootfs.sig" "http://os.archlinuxarm.org/os/$rootfs.sig"
for attempt in 1 2 3; do
    gpg --batch --keyserver hkps://keyserver.ubuntu.com --recv-keys "$fingerprint" && break
    [ "$attempt" -lt 3 ] || exit 1
    sleep 10
done
status=$(gpg --batch --status-fd 1 --verify "$dir/$rootfs.sig" "$dir/$rootfs")
echo "$status" | grep -q "^\[GNUPG:\] VALIDSIG .* $fingerprint\$" || {
    echo "$rootfs is not signed by $fingerprint" >&2
    exit 1
}

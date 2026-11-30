#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/packaging/appimage
app_id=io.github.fEst-GG.sone
binary=${SONE_BINARY:-$root/target/release/sone-gpui}
out=${OUT_DIR:-$root/target/appimage}
appdir=$out/AppDir
arch=$(uname -m)
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/crates/sone-gpui/Cargo.toml" | head -n 1)}

plugins_dir=$(pkg-config --variable=pluginsdir gstreamer-1.0)
scanner=$(pkg-config --variable=pluginscannerdir gstreamer-1.0)/gst-plugin-scanner
# Debian and Ubuntu report /usr/libexec here but ship the scanner under the library directory.
[ -x "$scanner" ] || scanner=$(pkg-config --variable=libdir gstreamer-1.0)/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner

rm -rf "$appdir"
DESTDIR=$appdir SONE_BINARY=$binary "$root/packaging/install.sh"
install -Dm755 "$here/AppRun" "$appdir/AppRun"
cp "$appdir/usr/share/applications/$app_id.desktop" "$appdir/$app_id.desktop"
cp "$appdir/usr/share/icons/hicolor/512x512/apps/$app_id.png" "$appdir/$app_id.png"
ln -s "$app_id.png" "$appdir/.DirIcon"

mkdir -p "$appdir/usr/lib/gstreamer-1.0" "$appdir/usr/libexec/gstreamer-1.0"
install -m755 "$scanner" "$appdir/usr/libexec/gstreamer-1.0/gst-plugin-scanner"
while read -r name; do
    optional=
    case $name in
        '?'*) optional=1; name=${name#?} ;;
    esac
    plugin=$plugins_dir/libgst$name.so
    if [ -e "$plugin" ]; then
        install -m755 "$plugin" "$appdir/usr/lib/gstreamer-1.0/"
    elif [ -z "$optional" ]; then
        echo "missing required GStreamer plugin: $name" >&2
        exit 1
    fi
done < "$here/gstreamer-plugins.txt"

is_excluded() {
    while read -r pattern; do
        case $1 in
            "$pattern"*) return 0 ;;
        esac
    done < "$here/excluded-libs.txt"
    return 1
}

for elf in "$appdir/usr/bin/sone-gpui" "$appdir/usr/libexec/gstreamer-1.0/gst-plugin-scanner" "$appdir"/usr/lib/gstreamer-1.0/*.so; do
    ldd "$elf" | awk '/=> \//{print $3}'
done | sort -u | while read -r lib; do
    name=$(basename "$lib")
    is_excluded "$name" || cp -L "$lib" "$appdir/usr/lib/$name"
done

patchelf --set-rpath '$ORIGIN/../lib' "$appdir/usr/bin/sone-gpui"
patchelf --set-rpath '$ORIGIN/../../lib' "$appdir/usr/libexec/gstreamer-1.0/gst-plugin-scanner"
for plugin in "$appdir"/usr/lib/gstreamer-1.0/*.so; do
    patchelf --set-rpath '$ORIGIN/..' "$plugin"
done
for lib in "$appdir"/usr/lib/*.so*; do
    patchelf --set-rpath '$ORIGIN' "$lib"
done

[ -n "${SKIP_PACKING:-}" ] && exit 0

appimagetool=${APPIMAGETOOL:-appimagetool}
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=$arch "$appimagetool" "$appdir" "$out/sone-gpui-$version-$arch.AppImage"

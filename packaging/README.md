# Packaging

Application id `io.github.fEst-GG.sone`, binary `sone-gpui`, package name `sone-native` (the AUR packages `sone` and `sone-bin` are the original application and install a different binary and application id; they share `~/.config/sone` and `~/.local/share/sone` with this one).

| Path | Purpose |
| --- | --- |
| `install.sh` | Installs the binary, desktop entry, metainfo, and icons under `DESTDIR` and `PREFIX` (default `/usr`) |
| `validate.sh` | `desktop-file-validate` and `appstreamcli validate` for the files in `data/` |
| `aur/` | `sone-native-bin` (also built by CI into the pacman package) and `sone-native-git` PKGBUILDs with `.SRCINFO`; `update-bin.sh VERSION` fills in the checksums from a published release |
| `arch/` | `package.sh` builds the tarball and the pacman package inside an Arch Linux container; `fetch-rootfs.sh` downloads the Arch Linux ARM root filesystem and verifies its signature |
| `appimage/` | `build.sh` assembles the AppDir and runs `appimagetool`; `AppRun`, the GStreamer plugin list, and the library exclude list |
| `crates/sone-gpui/Cargo.toml` | `[package.metadata.deb]` for `cargo-deb` and `[package.metadata.generate-rpm]` for `cargo-generate-rpm` |

CI: `.github/workflows/package.yml` builds every format for x86_64 and aarch64, each on a runner of its own architecture; its `arch` job also builds the pacman package from `aur/sone-native-bin/PKGBUILD` with the tarball it just made, in the `archlinux` image on x86_64 and in an image imported from the Arch Linux ARM root filesystem on aarch64; `release.yml` runs it for a `v*` tag, writes `SHA256SUMS`, and creates the release with every file; `packaging-check.yml` runs it for pull requests that touch packaging files.

## Installed files

| Path | Content |
| --- | --- |
| `/usr/bin/sone-gpui` | binary |
| `/usr/share/applications/io.github.fEst-GG.sone.desktop` | desktop entry; handles `x-scheme-handler/tidal` |
| `/usr/share/metainfo/io.github.fEst-GG.sone.metainfo.xml` | AppStream metadata |
| `/usr/share/icons/hicolor/{16,32,48,64,128,256,512}x*/apps/io.github.fEst-GG.sone.png` | icons |
| `/usr/share/licenses/<package>/LICENSE` | license (Arch, RPM); the deb carries it in `/usr/share/doc/sone-native/copyright` |

## Runtime dependencies

| Need | Arch | Debian / Ubuntu | Fedora |
| --- | --- | --- | --- |
| ALSA | `alsa-lib` | `libasound2` | `alsa-lib` |
| TLS | `openssl` | `libssl3` | `openssl-libs` |
| Keyboard, X11 | `libxkbcommon`, `libxkbcommon-x11`, `libxcb` | `libxkbcommon0`, `libxkbcommon-x11-0`, `libxcb1` | `libxkbcommon`, `libxkbcommon-x11`, `libxcb` |
| Wayland | `wayland` | `libwayland-client0` | `libwayland-client` |
| Vulkan loader (loaded at run time) | `vulkan-icd-loader` | `libvulkan1` | `vulkan-loader` |
| GStreamer core and plugins (base, good, bad for `dashdemux` and `hls`) | `gstreamer`, `gst-plugins-base`, `gst-plugins-good`, `gst-plugins-bad` | `libgstreamer1.0-0`, `gstreamer1.0-plugins-base`, `-good`, `-bad` | `gstreamer1`, `gstreamer1-plugins-base`, `-good`, `gstreamer1-plugins-bad-free` |
| AAC decoding | `gst-libav` (required) | `gstreamer1.0-libav` (required) | `gstreamer1-plugin-libav` (recommended; RPM Fusion) |
| Mixer state in the signal-path panel | `libpulse` (optional) | `pulseaudio-utils` (recommended) | `pulseaudio-utils` (recommended) |
| Master key in the secret service instead of a file | `gnome-keyring` or any provider (optional) | `gnome-keyring` (recommended) | `gnome-keyring` (recommended) |

The GPU driver (Mesa or the proprietary driver) comes from the system. Fontconfig is not linked by the binary. D-Bus is spoken natively (no `libdbus` link); the session bus must be running.

## AppImage

The AppImage bundles the binary, GStreamer core, the plugins listed in `appimage/gstreamer-plugins.txt`, and the shared libraries they link, except those in `appimage/excluded-libs.txt`.

- GStreamer plugins are bundled because a plugin only loads against the exact GStreamer core it was built with; mixing the bundled core with host plugins (or the reverse) fails on any host whose version differs from the build host's. `AppRun` points `GST_PLUGIN_SYSTEM_PATH_1_0` at the bundled directory so host plugins are never scanned, and keeps the registry in `~/.cache/sone`.
- Not bundled: glibc and `libstdc++`/`libgcc_s` (the build host's are older than the host's, and a driver loads against the host copies), the GPU stack (`libvulkan`, `libEGL`, `libGL*`, `libdrm`, `libgbm`, `libnvidia*`), Wayland, ALSA/PulseAudio/PipeWire/JACK client libraries (they must match the host's sound server and plugin configuration), `libsystemd`, `libudev`, and fontconfig/freetype/harfbuzz (they must match the host's font configuration). The AppImage needs the host's Vulkan loader, Wayland client library, and an audio stack.
- Libraries are found through `RUNPATH` (`$ORIGIN`), not `LD_LIBRARY_PATH`, so programs the app starts (browser for links) do not load bundled libraries.
- Built on Ubuntu 22.04 (glibc 2.35, GStreamer 1.20) for each architecture; it runs on distributions with an equal or newer glibc. `AppRun` points `SSL_CERT_FILE` at the host's CA bundle.
- No FUSE needed to build; running an AppImage needs FUSE 2 or `--appimage-extract-and-run`.

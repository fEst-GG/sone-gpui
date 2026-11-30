<div align="center">
  <img src="sone.png" alt="SONE" width="150">
  <h1>SONE</h1>
<p>The native desktop client for <a href="https://tidal.com">TIDAL</a> on Linux. Lossless streaming with bit-perfect ALSA output up to 24-bit/192kHz (MAX) — your DAC, not your browser's resampler.</p>

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue.svg)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/Platform-Linux-yellow.svg)]()

</div>

> [!IMPORTANT]
> Requires an active [TIDAL](https://tidal.com) subscription. Not affiliated with TIDAL.

https://github.com/user-attachments/assets/67d7a8ed-352b-4ce6-8b9c-70b7427a5f22

<p align="center">
  <img src="data/sone_homepage_readme.png" width="32%" alt="SONE Linux TIDAL client — home page with lossless streaming library" />
  <img src="data/sone_drawer_readme.png" width="32%" alt="SONE now playing drawer — Hi-Res FLAC playback with synced lyrics" />
  <img src="data/sone_theme_readme.png" width="32%" alt="SONE custom theme — native Linux music player with full color customization" />
</p>

## The Vision

The Linux desktop app TIDAL never built.

SONE gives Linux users a first-class streaming client. It delivers the complete, fully-featured experience you expect with seamless library management and a sleek, familiar workflow—and then supercharges it.

Direct-to-DAC bit-perfect ALSA output, a resizable-adaptive miniplayer, offline downloads, custom themes, Discord Rich Presence, and multi-service scrobbling (Last.fm, Libre.fm, ListenBrainz)—all in a native Linux app written in Rust, with its interface drawn on the GPU by [gpui](https://www.gpui.rs) instead of a web view.

<details>
<summary>Table of Contents</summary>

- [Features](#features)
- [Why SONE?](#why-sone)
- [Differences from the Tauri version](#differences-from-the-tauri-version)
- [Resource usage](#resource-usage)
- [Installing](#installing)
- [Building from source](#building-from-source)
- [Usage](#usage)
- [Custom theme file](#custom-theme-file)
- [Miniplayer on a tiling compositor](#miniplayer-on-a-tiling-compositor)
- [FAQ](#faq)
- [Tech Stack](#tech-stack)
- [Contributing](#contributing)
- [Disclaimer](#disclaimer)
- [License](#license)

</details>

## Features

### Audio

- **Lossless FLAC and MQA streaming** up to Hi-Res (24-bit/192kHz) with automatic quality fallback
- **Max streaming quality** — cap streaming at your preferred quality tier
- **Bit-perfect output** — no resampling, no dithering. Your DAC receives the unaltered decoded signal
- **Exclusive ALSA** — bypasses PipeWire/PulseAudio entirely for direct hardware access
- **Smart DAC matching** — automatically detects your hardware's supported formats and sample rates, picking the best fit
- **Signal Path Transparency** — see exactly what your audio is going through end-to-end. Probes the live GStreamer pipeline, follows your stream through the OS mixer (`pactl`) and any virtual sinks to the real output device, and reads that ALSA card's live hardware parameters; shows where resampling happens and flags every conversion, format mismatch, or volume alteration with a PRISTINE verdict for bit-clean playback
- **Volume normalization** (ReplayGain) with automatic context switching between album and track gain
- **Autoplay** — discovers and plays similar tracks when your queue ends
- **Gapless playback** — seamless, silence-free transitions between tracks in normal output mode. On by default, with automatic fallback when unavailable

### Interface

- **Custom themes** — 15 presets and a full color picker for accent and background with both light/dark mode
- **Lyrics** — synced lyrics display for supported tracks; click any line to jump to it
- **Miniplayer** — the main window turns into a compact player with album art, playback controls, and a resizable-adaptive layout
- **Full-screen player** — maximized view with album art, lyrics option and auto-hiding controls
- **Queue persistence** — picks up where you left off across restarts
- **MPRIS integration** — media keys, shuffle, repeat, seek, and desktop widget support
- **System tray** with playback controls and minimize-to-tray
- **Keyboard shortcuts** for all common actions with a built-in shortcut overlay; they work on any keyboard layout

### Library

- **Library management** — browse and sort your playlists, albums, artists, and mixes with playlist folder support
- **Library sidebar** — resizable from a collapsed strip to a full-width view with columns, list or grid views, and items pinned to the top
- **Offline downloads** — turn on downloads for Loved Tracks, a playlist or an album; everything in it is stored encrypted and plays without a connection, and tracks added to it later download on their own
- **Changes from your other devices** — likes, playlists and folders edited elsewhere show up when you return to the window
- **Content filters** — hide explicit or AI-generated tracks; filtered items are greyed out and never play, and AI-labelled content carries a badge everywhere
- **Share** — share tracks, albums, playlists, artists, and mixes with your friends via a direct TIDAL link
- **Deep links** — open `tidal://` URLs directly in SONE
- **Profile** — edit your bio, social links, and avatar

### Integrations

- **Scrobbling** — track your listening history on Last.fm, Libre.fm, and ListenBrainz with full ISRC and MusicBrainz metadata
- **Play reporting** — reports finished plays to TIDAL so Recently Played reflects what you listen to in SONE. On by default; turn it off in Settings → Scrobbling
- **Discord Rich Presence** — show what you're listening to with album art, track info, and a direct TIDAL link
- **Proxy support** — route everything through an HTTP, HTTPS, or SOCKS5 proxy, including audio playback, with optional username and password. If the proxy can't be reached, SONE stops rather than sending your traffic around it

### Not available in this version

Music video playback, TV mode, the OBS overlay and the MCP server are not part of this version.

## Why SONE?

SONE is a lightweight, native alternative to the official TIDAL web player and Electron-based unofficial clients.

- **Full audio quality** — browsers and Electron apps downsample audio to 48kHz before it leaves the application. SONE is native — it outputs at the source's original sample rate, up to 192kHz (TIDAL's max). Exclusive ALSA mode bypasses the system mixer entirely for bit-perfect output to your DAC.
- **Familiar interface** — a modern UI inspired by the streaming apps you already use
- **Direct hardware access** — GStreamer talks directly to your audio hardware. Lock your DAC to the exact source format, bypassing the system mixer
- **Lightweight** — written in Rust with a GPU-drawn interface and no browser engine inside
- **Encrypted at rest** — credentials, cache, downloads and settings are encrypted with AES-256-GCM
- **No telemetry, no tracking** — fully open source under GPL-3.0. SONE collects no telemetry and sends nothing to its developers. Finished plays are reported to TIDAL so Recently Played works; turn it off in Settings → Scrobbling

## Differences from the Tauri version

SONE follows the layout, colors and interactions of the Tauri (React) version of SONE, with these differences:

- **Clicks on tracks** — a single click on a track row plays it; a click on the row of the playing track pauses or resumes it.
- **Library sidebar** — drag its edge to resize it from a collapsed strip to an expanded view with columns; it offers list, compact list, grid and compact grid views, folders, and items pinned to the top.
- **Miniplayer** — the main window itself turns into the miniplayer and back; see [Miniplayer on a tiling compositor](#miniplayer-on-a-tiling-compositor) for the Hyprland rules.
- **Window focus** — SONE never moves, resizes, raises or focuses its window on its own; it does so only in response to your action.
- **Fonts** — the interface uses the bundled Google Sans, with bundled emoji and symbol fonts, so text looks the same on every system.
- **Offline downloads** — only the collections you turn on are downloaded; played tracks are never cached for offline use.
- **Lyrics** — a long active line wraps inside the panel instead of running past its edge.
- **Signal path** — the captions sit below the pipeline nodes.
- **Player bar** — empty while nothing is playing.
- **Not available** — music videos, TV mode, the OBS overlay, the MCP server, and interface zoom.

## Resource usage

Measured with `scripts/measure-usage.sh` ([procedure](benchmark/README.md)) on one machine (Ryzen 7 9800X3D, GeForce RTX 4090 with driver 620.73, Hyprland, 2560×1440 at 144 Hz, window 2546×1386), the same account, library and track, one app at a time, in the order of the table. Tauri version 0.23.0 with WebKitGTK 2.54.3, native version 0.24.0. Memory is the PSS of the whole process tree (the Tauri version includes its WebKit processes); CPU is the share of one core over 10 s, as top shows it.

| Scenario | RAM, Tauri | RAM, native | CPU, Tauri | CPU, native |
| --- | --- | --- | --- | --- |
| Home page, nothing playing | 470 MB | 183 MB | 0.2 % | 0.1 % |
| Playlist with the playing indicator in view | 519 MB | 201 MB | 63.0 % | 5.6 % |
| Home page, playing | 525 MB | 205 MB | 3.0 % | 0.8 % |
| Now-playing panel, queue | 528 MB | 211 MB | 13.0 % | 2.2 % |
| Now-playing panel, lyrics | 530 MB | 210 MB | 18.6 % | 6.3 % |
| Full-screen player | 535 MB | 217 MB | 21.7 % | 4.6 % |
| Paused | 533 MB | 216 MB | 0 % | 0.1 % |

GPU memory, as `nvidia-smi` reports it: Tauri 21–23 MB, native 104 MB, and 136–142 MB once the full-screen player has been open. The native version played the track from its offline FLAC copy and highlights lyrics word by word; the Tauri version streamed it as AAC and highlights lines.

## Installing

Each [GitHub release](https://github.com/fEst-GG/sone-gpui/releases) carries packages for x86_64 and aarch64 (arm64) in each of the formats below and a `SHA256SUMS` file.

### Debian and Ubuntu

The package is built on Ubuntu 22.04 and installs on Ubuntu 22.04 or newer and Debian 12 or newer.

```bash
sudo apt install ./sone-native_<version>-1_amd64.deb
```

On aarch64 the file is `sone-native_<version>-1_arm64.deb`.

### Fedora

The package uses Fedora package names for its dependencies and is built on the current Fedora release.

```bash
sudo dnf install ./sone-native-<version>-1.x86_64.rpm
```

On aarch64 the file is `sone-native-<version>-1.aarch64.rpm`.

### Arch Linux

```bash
sudo pacman -U ./sone-native-bin-<version>-1-x86_64.pkg.tar.zst
```

On aarch64 the file is `sone-native-bin-<version>-1-aarch64.pkg.tar.zst`; it targets Arch Linux ARM.

### AppImage

The AppImage runs on distributions with glibc 2.35 or newer. It uses the host's Vulkan loader, Wayland client library and audio stack. Running it needs FUSE 2, or `--appimage-extract-and-run` without it.

```bash
chmod +x sone-gpui-<version>-x86_64.AppImage
./sone-gpui-<version>-x86_64.AppImage
```

On aarch64 the file is `sone-gpui-<version>-aarch64.AppImage`.

The binary is `sone-gpui`; the application id is `io.github.fEst-GG.sone`; settings and data live in `~/.config/sone` and `~/.local/share/sone`.

The contents of the AppImage are described in [packaging/README.md](packaging/README.md#appimage).

## Building from source

**Rust** (stable):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

**System dependencies:**

<details>
<summary>Ubuntu / Debian</summary>

```bash
sudo apt install -y \
    build-essential pkg-config \
    libasound2-dev libdbus-1-dev libssl-dev \
    libfontconfig-dev libfreetype-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libvulkan1 \
    libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav \
    pulseaudio-utils
```

</details>

<details>
<summary>Fedora</summary>

```bash
sudo dnf install -y \
    gcc gcc-c++ make pkgconf-pkg-config \
    alsa-lib-devel dbus-devel openssl-devel \
    fontconfig-devel freetype-devel \
    libxkbcommon-devel libxkbcommon-x11-devel libxcb-devel wayland-devel vulkan-loader \
    gstreamer1-devel gstreamer1-plugins-base-devel \
    gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-plugin-libav \
    pulseaudio-utils
```

</details>

<details>
<summary>Arch Linux</summary>

```bash
sudo pacman -S --needed \
    base-devel \
    alsa-lib dbus openssl \
    fontconfig freetype2 \
    libxkbcommon libxkbcommon-x11 libxcb wayland vulkan-icd-loader \
    gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav \
    libpulse
```

</details>

`pactl` (from `pulseaudio-utils`, or `libpulse` on Arch) is used by the signal-path panel to read OS mixer state (sink format/rate, volume, mute) in Normal mode. SONE runs without it but the Normal-mode panel will show degraded info. Exclusive mode is unaffected.

For exclusive ALSA output, also install the GStreamer ALSA plugin: `gstreamer1.0-alsa` (Debian/Ubuntu), `gstreamer1-plugins-base-tools` (Fedora), or `gst-plugin-pipewire alsa-plugins` (Arch).

**Build and run:**

```bash
git clone https://github.com/fEst-GG/sone-gpui.git
cd sone-gpui
cargo build --release -p sone-gpui
./target/release/sone-gpui
```

The binary is `target/release/sone-gpui`. To install it system-wide with its desktop entry, icons, and metainfo:

```bash
sudo packaging/install.sh
```

`PREFIX` (default `/usr`) and `DESTDIR` are honored. For a single user, `PREFIX=$HOME/.local` installs under `~/.local` and `~/.local/bin` has to be on your `PATH`.

**Development:**

```bash
cargo run -p sone-gpui                                  # debug build
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Usage

1. Launch the app
2. Click **Get Login Code** and approve the code on the official [link.tidal.com](https://link.tidal.com).
3. Your library loads automatically — browse and play!

<details>
<summary>Troubleshooting</summary>

**No sound?**
Make sure GStreamer plugins are installed — you need at minimum `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, and `gstreamer1.0-libav` (or your distro's equivalents).

**Audio won't play with a proxy enabled?**
A proxy that requires a username and password needs GStreamer's curl source (`curlhttpsrc`), which SONE uses in place of the default HTTP source. Check whether you have it:

```bash
gst-inspect-1.0 curlhttpsrc
```

If it's missing, install the GStreamer "bad" plugin set and restart SONE — `gstreamer1.0-plugins-bad` (Debian/Ubuntu), `gst-plugins-bad` (Arch), `gstreamer-plugins-bad` (openSUSE), or `gstreamer1-plugins-bad-free` on Fedora 42+ (`gstreamer1-plugins-bad-free-extras` on Fedora 41 and earlier). Curl support is a build-time option, so the element can be missing even when the package is installed.

**Playback errors in exclusive/bit-perfect mode?**
SONE automatically detects your DAC's supported formats and sample rates, but if playback still fails, your hardware may not support the source format at all. Try a lower quality tier or switch to normal output mode.

</details>

## Custom theme file

The theme presets/custom colors are stored in `~/.config/sone/theme.json`.

SONE reads the file at startup and **watches it while running**, so an external
edit is applied straight away — even when SONE is unfocused or sitting in the
tray. The watch can miss edits: it may fail to start (SONE logs a warning), it
is not re-armed for the rest of the session if the config directory is deleted
and recreated, and on filesystems where inotify does not work (NFS, sshfs, some
overlay mounts) it starts but then never fires. In all of these the file is
still read at startup, so restarting SONE always applies it.

```json
{
    "version": 1,
    "preset": "custom",
    "custom": {
        "accent": "#3B82F6",
        "background": "#0E1118"
    }
}
```

- `preset` = `"custom"`, or one of the built-in preset names (e.g. `"Ocean"`, `"Forest"`, `"Noir"`), case-sensitive.
- `custom.accent` / `custom.background` = `#RGB` or `#RRGGBB` colors.
- Both keys are required, even when `preset` names a built-in — `{"preset": "Ocean"}` on its own is rejected.
- Strict JSON only: comments and trailing commas are not accepted.

When `preset` names a built-in, that preset's colors win and `custom` is ignored
for display. SONE rewrites `custom` to match the preset the next time you change
the theme in Settings.

A file SONE cannot parse is left alone and the in-app theme is kept. Fix the
file and the watcher picks it up, or change the theme in Settings to overwrite
it.

## Miniplayer on a tiling compositor

The miniplayer is the main window in a small layout. Opening it renames the
window to `SONE Miniplayer` and asks for the miniplayer size; leaving it renames
the window back to `SONE` and restores the previous size. SONE does not ask the
compositor to float the window, so on a tiling compositor add a rule that floats
it by its title.

On Hyprland, a window rule that matches the title is not applied when a window
is renamed, so react to the title change instead. Hyprland does not let a
floating window resize itself, so the miniplayer size is set here (`x` is the
width, `y` the height). Pinning keeps the miniplayer on every workspace:

```lua
hl.on("window.title", function(w)
    if w.title == "SONE Miniplayer" then
        hl.dispatch(hl.dsp.window.float({ action = "enable", window = w }))
        hl.dispatch(hl.dsp.window.resize({ x = 370, y = 195, window = w }))
        hl.dispatch(hl.dsp.window.pin({ action = "enable", window = w }))
    elseif w.title == "SONE" then
        hl.dispatch(hl.dsp.window.pin({ action = "disable", window = w }))
        hl.dispatch(hl.dsp.window.float({ action = "disable", window = w }))
    end
end)
```

A window rule on the same title floats and sizes a window restored from the tray
while the miniplayer is open, which starts with that title, and removes
Hyprland's border, shadow and rounding from the miniplayer, which draws its own:

```lua
hl.window_rule({
    match = { title = "^SONE Miniplayer$" },
    float = true,
    pin = true,
    size = { 370, 195 },
    border_size = 0,
    no_shadow = true,
    rounding = 0,
    decorate = false,
})
```

## FAQ

<details>
<summary>Is SONE free and open source?</summary>

Yes. SONE is fully open source under the GPL-3.0 license, with no telemetry or tracking — SONE itself collects nothing about you. Your play history is reported to TIDAL so Recently Played reflects what you play in SONE; disable it in Settings → Scrobbling.

</details>

<details>
<summary>Do I need a TIDAL subscription?</summary>

Yes. SONE is a client for TIDAL and requires an active paid TIDAL subscription. SONE is an independent project and is not affiliated with or endorsed by TIDAL.

</details>

<details>
<summary>Which Linux distributions are supported?</summary>

Any modern Linux distribution with the system dependencies listed in [Building from source](#building-from-source).

</details>

<details>
<summary>Does SONE support offline downloads?</summary>

Yes. Turn on downloads for Loved Tracks, a playlist or an album. Its tracks are stored encrypted in `~/.local/share/sone/offline/` and play without a connection; tracks added to it later, from any device, download on their own, and removing a track deletes its file unless another downloaded collection still has it.

</details>

<details>
<summary>I'm getting a "Device busy" error in exclusive or bit-perfect mode</summary>

Your system's sound server (PulseAudio or PipeWire) or another application is already using the ALSA device. Exclusive and bit-perfect modes need direct hardware access — only one application can hold the device at a time.

To fix this, either close the other application using the device, or select a different output device in SONE's settings.

</details>

<details>
<summary>What is the difference between exclusive mode and bit-perfect mode?</summary>

Both bypass your system's sound server (PulseAudio/PipeWire) and write directly to the ALSA hardware device. The difference is in how much processing happens before audio reaches your DAC.

**Exclusive mode** locks the ALSA device so no other application can use it. Audio is converted to a fixed format (32-bit integer, stereo) while preserving the source's native sample rate — no resampling occurs. You still have software volume control and volume normalization (ReplayGain).

**Bit-perfect mode** goes a step further. There is zero processing — no format conversion, no resampling, no volume control. The decoded audio reaches your DAC exactly as it was encoded. The volume slider is locked at 100% and disabled. This is the mode to use if you want the purest signal path to your DAC.

In short: exclusive gives you direct hardware access with volume control. Bit-perfect gives you a completely unaltered signal.

</details>

## Tech Stack

- **Language:** Rust
- **UI:** [gpui](https://www.gpui.rs) through gpui-kit
- **Audio:** [GStreamer](https://gstreamer.freedesktop.org/)
- **Config:** `~/.config/sone/`

## Contributing

Issues and pull requests are welcome on [GitHub](https://github.com/fEst-GG/sone-gpui). To set up a development environment, follow the [Building from source](#building-from-source) instructions. AI-assisted contributions are welcome, as long as they're reviewed and manually tested.

If you enjoy using SONE, consider giving the project a star to help others find it.

## Disclaimer

SONE is an independent, community-driven project. It is **not affiliated with, endorsed by, or connected to TIDAL** in any way. All content is streamed directly from TIDAL's service and requires a valid paid subscription. Downloads are stored encrypted for playback inside SONE only; SONE does not redistribute or circumvent protection of any content. As with any third-party client, please be aware of TIDAL's terms of use.

SONE is developed with AI assistance; every change is reviewed and tested before release.

All trademarks belong to their respective owners.

## License

[GPL-3.0-only](LICENSE)

---

**TL;DR** — SONE is an open-source, native Linux desktop client for TIDAL written in Rust, with a GPU-drawn interface. It streams lossless FLAC and Hi-Res audio up to 24-bit/192kHz, with exclusive ALSA output that bypasses PulseAudio and PipeWire entirely for bit-perfect playback directly to your DAC, and downloads the collections you choose for offline listening. Lightweight and encrypted at rest, with no telemetry or tracking.

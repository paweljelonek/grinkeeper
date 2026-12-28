<p align="center">
  <img src="assets/icon.svg" alt="Grinkeeper icon" width="112">
</p>

<h1 align="center">Grinkeeper</h1>

<p align="center">
  A small tray app that keeps your computer awake and your status available
  by simulating input when you step away.
</p>

<p align="center">
  <a href="https://github.com/paweljelonek/grinkeeper/actions/workflows/ci.yml"><img src="https://github.com/paweljelonek/grinkeeper/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/paweljelonek/grinkeeper/releases"><img src="https://img.shields.io/github/v/release/paweljelonek/grinkeeper?include_prereleases" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/paweljelonek/grinkeeper" alt="License"></a>
</p>

## Features

- Mouse movement, Shift key, both, or scroll
- Idle time from 5 s to 1 h - real mouse and keyboard use always resets it
- Start, pause and mode switching from the tray
- Optional notifications and launch at login

## Install

Download a package for your system from
[Releases](https://github.com/paweljelonek/grinkeeper/releases).
Each one comes for `x86_64` (Intel, AMD) and `arm64`.

| System | Package | How |
|---|---|---|
| Windows 10, 11 | `.exe` or portable `.zip` | Run it. If SmartScreen appears: **More info > Run anyway** |
| macOS 11+ | `.dmg` | Drag to Applications, see below |
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./grinkeeper-*.deb` |
| Fedora | `.rpm` | `sudo dnf install ./grinkeeper-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./grinkeeper-*.rpm` |
| Arch and others | `.AppImage`, `.tar.gz` | `chmod +x` the AppImage and run it |

**macOS:** the app is not notarized, so the first start is blocked. Open
**System Settings > Privacy & Security** and click **Open Anyway**. Then allow
Grinkeeper under **Accessibility** in the same place. After an update, remove it
from that list and add it again.

## Compatibility

| System | Status |
|---|---|
| Linux X11 | Input tested in CI |
| Linux Wayland: Sway | Input tested in CI |
| Linux Wayland: Hyprland and other wlroots style desktops | Should work |
| Linux Wayland: GNOME, KDE Plasma | Should work, asks for permission once |
| Windows, macOS | See the release notes |

GNOME needs the
[AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/)
to show tray icons (Ubuntu has it built in). Without a tray, the settings window
opens instead.

## Build

Needs [Rust](https://rustup.rs) 1.95 or newer.

```bash
cargo run --release
cargo test
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how it works.

## License

[MIT](LICENSE). Rust successor of
[keep-presence-gui](https://github.com/paweljelonek/keep-presence-gui), based on
the idea of [keep-presence](https://github.com/carrot69/keep-presence) (CC0-1.0).

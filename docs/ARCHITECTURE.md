# Architecture

Grinkeeper is one binary that plays two roles:

- **Tray process** - owns the configuration, the tray icon and the presence engine.
- **Window process** - the same binary started with `--window settings` or
  `--window about`. It talks to the tray process over stdin / stdout, one JSON
  message per line, and exits when the pipe closes.

Separate processes keep the GUI event loop away from the tray event loop and
free all GUI memory when no window is open.

## Modules

| Module | Responsibility |
|---|---|
| `config` | Settings, validation, atomic load / save |
| `engine` | Decides when to act; no OS calls, driven by `Clock` and `Backend` traits |
| `runner` | Background thread around the engine |
| `backend` | `Backend` implementations: idle time and input simulation |
| `app` | Reacts to events from the tray, engine and windows |
| `tray` | Tray icon and menu |
| `ui`, `ipc` | egui windows and their message protocol |
| `autostart`, `instance`, `paths` | System integration |

## Platform backends

| Platform | Idle time | Input |
|---|---|---|
| Windows | `GetLastInputInfo` | `SendInput` |
| macOS | `CGEventSource` | `CGEvent` (needs Accessibility), plus an `IOPMAssertion` user activity report |
| Linux X11 | MIT-SCREEN-SAVER | XTEST |
| Linux Wayland, wlroots | `ext-idle-notify-v1` | `wlr-virtual-pointer`, `virtual-keyboard` |
| Linux Wayland, GNOME / KDE | `ext-idle-notify-v1` or Mutter `IdleMonitor` | RemoteDesktop portal (asks for consent once) |

`/dev/uinput` is not used on purpose: the udev rule it needs would let every
program of the user inject input.

## Theme

`ui::theme` applies the chosen theme to a window. For the system theme, egui asks
Windows and macOS itself. On Linux, X11 and Wayland alike, the color scheme comes
from the Settings portal when a window opens. Without an answer the theme is dark.

## Window position

Each window process saves its own position to `window-<name>.json` when it ends,
so the position is kept even if the tray process quits first. A position outside
every monitor is replaced by the center of the main one. Wayland does not let
programs read or set positions, so there the desktop chooses.

## Virtual desktops

Few systems let a program bring its window to the current desktop, but a new
window always opens there. So a window that is open without focus closes when the
user asks for it, and the tray process opens it again. The settings window sends
every edit as a draft, so unsaved changes survive.

## Tests

- The engine runs against a fake clock and a fake backend, so tests never wait.
- File and registry code takes its location as a parameter, so tests never touch
  real user settings.
- CI runs the X11 backend under Xvfb and the wlroots backend under headless Sway.

# Changelog

## Unreleased

- Windows open where they were closed, except on Wayland, which does not allow it.
- The first window opens in the center of the main monitor, not of another one.
- Choosing Configure or About while the window is open on another virtual desktop
  brings it to the current one. Unsaved settings are kept.

## 0.1.0-preview.2

- Choose a light, dark or system theme for the windows.
- New icon: a grinning cat. Only the grin stays while the app is paused.
- The About window shows the app icon and no longer has a Close button.
- Security, Linux: updated D-Bus libraries fix RUSTSEC-2026-0740 and
  RUSTSEC-2026-0741, which could cut the app off from D-Bus, crash it or use up
  its memory.

On macOS, remove Grinkeeper from the Accessibility list after the update and add
it again. The packages are still not signed.

## 0.1.0-preview

First public preview.

- Keeps the computer awake by moving the mouse, pressing Shift, both, or
  scrolling after a chosen idle time.
- Tray icon with quick start, pause and mode switching.
- Settings window, optional notifications and launch at login.
- Windows, macOS and Linux (X11 and Wayland), each for x86_64 and arm64.
- The packages are not signed yet.

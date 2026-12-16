<div align="center">

<img src="res/settpixel.ico" width="88" alt="SETTPixel's icon">

# SETTPixel

**A Dynamic Island for Windows 11. A small native Rust app, no web view, light on memory.**

</div>

SETTPixel is a personal fork of [PixelPerch](https://github.com/Rover1218/PixelPerch)
by Rover1218 (MIT), cut down and rebranded. It sits on the screen as a small
pill with the SETTPixel icon (grey tile, yellow eyes). Point at it and it opens.

## What is in it

- **Island**: hanging notch or floating pill, opens on hover, springs animated by
  Windows.UI.Composition. Closed states, in order: Icon, Pill, Clock, Thin line,
  Hidden (OLED). The idle icon's eyes follow the pointer. Shrinks to a line or
  hides over maximised/fullscreen windows.
  Can keep a strip of the work area free. Follows the mouse across monitors.
- **Look**: glass or solid, opacity 20–100, wallpaper theme (colour from the
  desktop picture), Windows accent colour, custom themes, 11 built-in themes.
- **Popups**: volume, microphone, Caps Lock, brightness, Bluetooth connected or
  gone, Wi-Fi joined/left, timer, reminders, tool notices, errors.
- **Tabs**: Music, AI, Calendar, Todo, Notes, Widgets, Wallpapers, Search, Tools,
  File shelf, Clipboard, Quick Controls. Each can be switched off. Widgets has
  weather and a timer with quick choices, Apple-style minute/second wheels,
  a one-click Pomodoro (25 min focus / 5 min break by default, both changed in
  Settings, Tabs) and three timer sounds with adjustable volume (bundled WAVs,
  test button in Settings). Timer and Pomodoro state and the last custom wheel picks come back
  after the app is closed and reopened. Calendar quick-add accepts `18h00 cabeleireiro`,
  `12/12 às 18h`, `sexta 11/12`, `daqui a 10 minutos`, `1º de janeiro`,
  `cabeleireiro amanhã 9h30`, `sexta-feira que vem 15h`, `12 de dezembro às
  18h`, `depois de amanhã 10h`, `ao meio-dia`, `meia-noite`, `em 10 minutos`
  and the English forms.
- **Converter** (in Tools): pictures to PNG, JPG, GIF, ICO, PDF, TIFF or BMP;
  sound and video to MP3, M4A, WAV, FLAC (video also MP4 and 720p MP4);
  subtitles SRT/VTT/ASS/SSA between each other; Word/Excel/PowerPoint/PDF via
  Office or LibreOffice; DOCX/DOCM/DOTX/ODT/EPUB to TXT or Markdown without
  Office. Files stay next to the originals and are never overwritten.
- **Settings**: a controls icon in the top-right corner of the open island (and
  the tray icon) opens the Settings window with orange-titled sections on every
  page, tabs on/off and drag-to-reorder (grip at the left of each shown tab),
  themes, shortcuts, calendars, language (English, Português do Brasil),
  search across every page, and updates. Data & about also exports/imports the
  settings file and restores defaults.
- **Updater**: signed GitHub release feed, checked and installed from Settings.

Removed from the upstream fork: task manager, screen time, notifications, file
preview (Space), dock/taskbar replacement, Microsoft Store build and MSIX
package identity.

## Build

Needs Rust with the Visual Studio C++ build tools.

```powershell
cargo test
.\scripts\build.ps1
```

`build.ps1` runs the tests, moves a running/locked exe aside and builds
`target\release\SETTPixel.exe` for local testing. `release.ps1 -Version x.y.z`
builds and signs the update files and portable zip. The timer chimes live in
`res/sounds` and are regenerated with `python scripts/make-sounds.py`. Run the
checklist in `scripts/smoke-test.md` after UI changes.

The app is `target\release\SETTPixel.exe`. Settings live in `data\config.toml`
next to the exe. Renamed to `SETTPixel-Setup.exe`, the same exe installs,
updates and uninstalls itself.

Updates are checked against `res/update-key.txt`. The private half lives outside
the repository in `..\SETTPixel-Keys\update-key.txt`; back it up.

## Licence

[MIT](LICENSE). Original work Copyright (c) 2026 Rover1218. SETTPixel changes
Copyright (c) 2026 Otavio Zanon. Third-party logos in `res/brands` belong to
their owners.

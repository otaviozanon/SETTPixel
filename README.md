<div align="center">

<img src="res/settpixel.ico" width="88" alt="SETTPixel icon">

# SETTPixel

**A Dynamic Island for Windows 11.** Small native Rust app: no web view, light on memory.

</div>

SETTPixel is a personal fork of [PixelPerch](https://github.com/Rover1218/PixelPerch) by Rover1218 (MIT), rebranded and cut down for daily use. It sits at the top of the screen as a small pill with the SETTPixel icon (grey tile, yellow eyes); point at it and it opens.

## Features

- **Island** - hanging notch or floating pill, hover to open with Compositor springs. Closed states: Icon, Pill, Clock, Thin line, Hidden. The icon's eyes follow the pointer. Shrinks to a line or hides over maximised/fullscreen windows. Follows the mouse across monitors and can reserve a work-area strip.
- **Look** - glass or solid, opacity, wallpaper theme, Windows accent colour, custom themes and 11 built-in themes.
- **Popups** - volume, microphone, Caps Lock, brightness, Bluetooth, Wi-Fi, timer, reminders, tool notices and errors.
- **Tabs** - Music, AI, Calendar, Todo, Notes, Widgets, Wallpapers, Search, Tools, File shelf, Clipboard and Quick Controls. Each tab can be hidden or reordered.
- **Widgets** - weather and timer with quick starts, Apple-style minute/second wheels, configurable Pomodoro, three bundled chimes and volume control. Timer, Pomodoro state and last wheel picks survive restarting the app.
- **Calendar** - quick add in English and Portuguese: `18h00 cabeleireiro`, `12/12 às 18h`, `amanhã 9h30`, `sexta-feira que vem 15h`, `12 de dezembro às 18h`, `depois de amanhã 10h`, `daqui a 10 minutos`, `ao meio-dia`, `meia-noite`, `1º de janeiro`.
- **Converter** (Tools) - images, media, subtitles and documents:

  | Family | Outputs |
  | --- | --- |
  | Image | PNG, JPG, GIF, ICO, PDF, TIFF, BMP; several pictures into one PDF |
  | Video / Audio | MP4, MP4 720p, M4A, MP3, WAV, FLAC |
  | Subtitles | SRT, VTT, ASS from SRT/VTT/ASS/SSA |
  | Office / PDF | PDF, Word, Excel, PowerPoint, RTF, TXT, JPG, PNG via Microsoft Office or LibreOffice |
  | No Office needed | DOCX/DOCM/DOTX/ODT/EPUB to TXT or Markdown |

  Files stay next to the originals and are never overwritten.
- **Settings** - orange section headings, tabs on/off with drag reorder, themes, shortcuts, calendars, language (English / Português do Brasil), search across every page with highlighted matches, and updates. **Data & about** exports/imports `config.toml` and restores defaults.
- **Updates** - signed GitHub release feed, checked and installed from Settings.

## Download

Grab `SETTPixel.exe` from Releases and run it. Portable single executable; no installer or runtime needed. Settings live in `data\config.toml` next to the exe.

Renamed to `SETTPixel-Setup.exe`, the same exe installs, updates and uninstalls itself.

Requires Windows 11 x64.

## Build

Needs Rust with the Visual Studio C++ build tools.

```powershell
cargo test
.\scripts\build.ps1
```

- `build.ps1` runs tests, moves a running/locked exe aside and builds `target\release\SETTPixel.exe`.
- `release.ps1 -Version x.y.z` builds and signs the release files and portable zip. Updates are checked against `res/update-key.txt`; the private half lives in `..\SETTPixel-Keys\update-key.txt` and should be backed up.
- Timer chimes live in `res\sounds`; regenerate with `python scripts/make-sounds.py`.
- Run `scripts\smoke-test.md` after UI changes.

## Licence

[MIT](LICENSE). Original work Copyright (c) 2026 Rover1218. SETTPixel changes Copyright (c) 2026 Otavio Zanon. Third-party logos in `res/brands` belong to their owners.

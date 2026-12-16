# Real files checklist

Unit tests use generated data. Before calling a converter change done, run the
real-file checks below with files produced by real programs.

## Documents and subtitles (no Office needed)

```powershell
$env:NP_DOCS = 'C:\path\to\docs'   # .docx .docm .dotx .odt .epub
cargo test real_documents_extract_text -- --ignored --nocapture
$env:NP_SUBS = 'C:\path\to\subs'   # .srt .vtt .ass .ssa, UTF-8, UTF-16 or ANSI/Windows-1252
cargo test real_subtitles_convert -- --ignored --nocapture
```

Checks: every document gives non-empty text, every subtitle converts to each
other format, ANSI subtitles keep Portuguese accents.

## Video with audio

```powershell
$env:NP_FILM = 'C:\path\to\clip-with-audio.mp4'
cargo test a_film_is_converted_and_can_be_stopped -- --ignored --nocapture
```

Checks MP4 720p, MP4, M4A, MP3, WAV, FLAC and cancel cleanup. A video with no
audio track can't extract audio; that is expected.

## Office and LibreOffice

```powershell
$env:NP_DOCS = 'C:\path\to\docs'      # files expected by the test
$env:NP_SOFFICE = 'C:\...\soffice.exe'
cargo test office_converts_documents -- --ignored --nocapture
cargo test libreoffice_converts_documents -- --ignored --nocapture
```

## Pictures

PNG, JPG, GIF, ICO, PDF, TIFF and BMP round-trip through WIC in unit tests.
For a manual check, convert a phone photo (EXIF rotation) and a transparent PNG
to each format; GIF/BMP/JPG flatten transparency on white.

Known limits: animated GIF/WebP input converts its first frame only. PDF merge,
split, rotate and watermark, WebP/AVIF output, video trimming/frames and
archives are left to SETTConverter.

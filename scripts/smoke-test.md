# Visual smoke test

Run after any UI change, on the release exe (`.\scripts\build.ps1`):

- Island closed: icon shows, eyes follow the pointer; hover opens after the delay.
- Open island: tabs in configured order, drag a tab by its grip to reorder, wheel scrolls tabs and content.
- Timer: wheels animate; 0 min / 0 s rejected; countdown reaches zero and the face shows `Acabou` (PT) / `Time's up` (EN) without clipping.
- Pomodoro: Focus -> Break -> Focus swaps automatically; phase label fits inside the ring.
- Timer sound: Settings > Tabs > Pomodoro; each of the 3 sounds plays from Test, volume 0 is silent, slider updates immediately.
- Settings, every page: orange section headings, cards hold their rows, no text clipped at the default window size and at the minimum width.
- Calendar: add `18h00 cabeleireiro`; preview shows 18:00 today and title `Cabeleireiro`.
- Calendar: `12/12 às 18h`, `sexta 11/12`, `daqui a 10 minutos` and `1º de janeiro` give the right date/time/title.
- Settings search: type `volume`, `tema` or `atalho`; results cover every page, subtitle counts them, matched words show in orange, Clear x and Esc clear, clicking a page returns to it.
- Settings scrollbar: a thin thumb shows on pages taller than the window, follows wheel/touch scroll and reaches the bottom on long pages; check narrow window title and subtitle do not clip with the search box.
- Settings backup: export settings, import that file, restore defaults after confirming yes/no; cancel dialogs leave settings unchanged.
- Timer restart: start, pause or Pomodoro, close and reopen the app; the countdown/paused phase/done state comes back, the last custom wheel picks are remembered, and an expired running timer comes back done.
- Converter: PNG -> GIF/ICO; SRT -> VTT/ASS; DOCX -> TXT/MD without Office; video -> M4A/FLAC.
- Language switch EN <-> PT-BR: no `?` or accented words broken.
- Sounds need a real speaker check; tests only verify WAV headers, peak level and volume scaling.

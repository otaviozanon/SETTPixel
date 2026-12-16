# Visual smoke test

Run after any UI change, on the release exe (`.\scripts\release.ps1`):

- Island closed: icon shows, eyes follow the pointer; hover opens after the delay.
- Open island: tabs in configured order, drag a tab by its grip to reorder, wheel scrolls tabs and content.
- Timer: wheels animate; 0 min / 0 s rejected; countdown reaches zero and the face shows `Acabou` (PT) / `Time's up` (EN) without clipping.
- Pomodoro: Focus -> Break -> Focus swaps automatically; phase label fits inside the ring.
- Timer sound: Settings > Tabs > Pomodoro; each of the 3 sounds plays from Test, volume 0 is silent, slider updates immediately.
- Settings, every page: orange section headings, cards hold their rows, no text clipped at the default window size and at the minimum width.
- Calendar: add `18h00 cabeleireiro`; preview shows 18:00 today and title `Cabeleireiro`.
- Converter: PNG -> GIF/ICO; SRT -> VTT/ASS; DOCX -> TXT/MD without Office; video -> M4A/FLAC.
- Language switch EN <-> PT-BR: no `?` or accented words broken.
- Sounds need a real speaker check; tests only verify WAV headers, peak level and volume scaling.

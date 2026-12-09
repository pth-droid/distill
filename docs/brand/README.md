# Distill app icon

- `app-icon.png` (1024x1024) is the master. `src-tauri/icons/icon.ico` is made from it
  (frames 256, 128, 64, 48, 40, 32, 24, 20 and 16 px):
  `magick docs/brand/app-icon.png -define icon:auto-resize=256,128,64,48,40,32,24,20,16 src-tauri/icons/icon.ico`
- The shell (`src-tauri`) embeds the .ico into `Distill.exe`; the installer script uses it for the
  installer and the uninstaller.
- Meaning: nested topographic contour rings (the "Learning Atlas" idea in `DESIGN.md`) with one amber
  dot as the summit, the core idea left after distilling. Colours: night ground `#0e1416`, soft white
  `#eef3f1`, amber `#f5a524`.
- Made on 2026-12-05 with Codex (`multix openai generate --driver codex`) from this prompt: a flat vector
  app icon, deep night-teal background, three nested organic contour rings in soft off-white, one solid
  amber dot slightly right of centre, no text, generous padding, readable at 16 px.

# Status

**Stage 1 (app shell): done**, checked on the shop PC.

**Stage 2 (ID cards): all five built, waiting for the owner's check on the shop PC.**
- Aadhaar: vector A4 layout; matches Python pixel for pixel on fake files, apart from faint edge differences.
- Ayushman, E-Shram, EPIC, Senior Citizen: each card side is drawn once from the source PDF at 600 DPI
  onto a vector A4 sheet. Same crops, card size and cut lines as Python; no longer pixel-identical (on
  purpose). Not yet seen: real cards, especially Indian-language text.
- Preview shows the first three pages before printing.
- Output is Print (Windows dialog, actual size) or Save PDF; replaces the Python folders. Kept sheets:
  `%APPDATA%\\ComputerWorld\\prints`, 1 day by default. Printing is not yet tried on a real printer.
- Not done: Aadhaar PVC PNG export.
- Known: the Aadhaar output can be larger than Python's (identical fonts are not merged across cards).

**Stage 3 (photos): passport photos built, waiting for the owner's check.** Frame each photo (drag,
zoom, rotate, head guide), four layouts from the batch maker, gap, cut marks, copies per person, print
or Save PDF. Not yet tried: 4x6 paper on the real printer (side margin is narrow, may need borderless).
Next: photo slicer, photo sheets.
Form photo, signature and thumb print resizer: built (`crates/tools/forms`), not yet tried on real
phone pictures. Size presets are only starting values. A file below the minimum KB is padded with a
comment block, which leaves the picture unchanged.

**Stage 4 (PDF tools and Media): built, waiting for the owner's check.**
- PDF tools: Compress, Convert images, Images to PDF, PDF to JPG / Flatten (`crates/tools/converter`).
  Compressed and flat PDFs are pictures of the pages, so their text cannot be selected.
- Media: Download audio, audio cut and join, video split and join (`crates/tools/media`). Uses
  `ffmpeg`, `ffprobe`, `yt-dlp` and optionally Deno from the Settings folder, beside the app, or PATH.
- Not yet tried on Windows by hand: dialogs, printing, downloads, the hidden console window, Cancel.
- Known: closing the app during a media job can leave the program running and a `part-` file behind.
- Not done: HEIC/AVIF input, password-protected PDFs in these tools.
- Ideas, not approved: PDF merge/split/reorder, remove a known PDF
  password, scan cleanup.

Source scripts are kept privately in the Claude Project.
Not checked yet: startup time and RAM on the shop PC.

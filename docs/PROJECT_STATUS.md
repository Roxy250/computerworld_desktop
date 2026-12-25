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
Next: photo slicer, photo sheets, form photo resizer.

Source scripts are kept privately in the Claude Project.
Not checked yet: startup time and RAM on the shop PC.

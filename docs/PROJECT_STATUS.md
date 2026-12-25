# Status

**Stage 1 (app shell): done**, checked on the shop PC.

**Stage 2 (ID cards): all five built, waiting for the owner's check on the shop PC.**
- Aadhaar: vector A4 layout; matches Python pixel for pixel on fake files, apart from faint edge differences.
- Ayushman, E-Shram, EPIC, Senior Citizen: rendered at 300 DPI as in Python. Same positions on fake files;
  mean pixel difference under 2/255 (renderer anti-aliasing and substitute fonts for unembedded text).
  Not yet seen: real cards, especially Indian-language text.
- Output is Print (Windows dialog, actual size) or Save PDF; replaces the Python folders. Kept sheets:
  `%APPDATA%\\ComputerWorld\\prints`, 1 day by default. Printing is not yet tried on a real printer.
- Not done: Aadhaar PVC PNG export.
- Known: the Aadhaar output can be larger than Python's (identical fonts are not merged across cards).

Source scripts are kept privately in the Claude Project.
Not checked yet: startup time and RAM on the shop PC.

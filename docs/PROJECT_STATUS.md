# Status

**Stage 1 (app shell): done**, checked on the shop PC.

**Stage 2 (ID cards): in progress.**
- Aadhaar A4 layout is built: password from file name, 4 cards a page, output and `processed_cards`
  folders as in the Python tool. Matches the Python output pixel for pixel on fake files, apart from
  faint anti-aliasing on cut lines and border corners. Waiting for the owner's check on the shop PC.
- Not done: Aadhaar PVC PNG export; Ayushman, E-Shram, EPIC, Senior Citizen.
- Known: the output file can be larger than Python's (identical fonts are not merged across cards).

Source scripts are kept privately in the Claude Project.
Not checked yet: startup time and RAM on the shop PC.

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

**Stage 3 (photos): all tools built, waiting for the owner's check.** Frame each photo (drag,
zoom, rotate, head guide), four layouts from the batch maker, gap, cut marks, copies per person, print
or Save PDF. Not yet tried: 4x6 paper on the real printer (side margin is narrow, may need borderless).
Photo sheets and slicer (`crates/tools/sheets`): built 26 Dec, checked only with made-up pictures.
- Photo sheets: grid (default 60 x 63.2 mm, 36 a page set), 2x3 (2:3 or wide 73 x 85 mm, optional
  background, plain shadow), Polaroid (cut marks), stickers (5 mm page edge, rows packed tallest first).
  The 2x3 script stretched photos; this one crops instead.
- Slicer: finds photos and the signature under each in pure Rust (no OpenCV). Boxes can be removed or
  drawn before saving. **Needs real scanned sheets to tune detection.**
- Left out: the heart collage script (not in the tool list).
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
- Merge and split (3 Jan, branch `tools/pdf-pages`, owner still to try): join, reorder, turn, leave
  out and split pages; takes locked PDFs when the password is typed. Pages with filled boxes or
  stamps are saved as pictures. Checked by tests and a screen check on Linux, not on Windows by hand.
- Not done: HEIC/AVIF input, password-protected PDFs in the other four tools.
- Ideas, not approved: scan cleanup.

**QR codes: built 26 Dec, waiting for the owner's check** (`crates/tools/qr`). Link or map, WhatsApp,
UPI payment, contact card, text; logo, picture behind, colour, Save PNG, print on A4. Sample codes
were read by two software readers, not yet by a phone. Not done: animated GIF codes. Uses the small
`qrcode` crate.

**First test on the shop PC (26 Dec):** fixed paste (egui clipboard was off), clearer ID card file
names, and replaced the Windows print dialog with an in-app print window with preview
(`crates/printui`). Print window not yet tried on a real printer. **Open: the app froze once with one
CPU core busy; cause not found, waiting for the owner to say what was running.**

**Stage 5 (billing): all five parts built, waiting for the owner's check** (`crates/tools/billing`).
- Billing page (F2): category tabs, search, most-used first; bill on the right. Digits set the
  quantity, Enter = cash, or UPI. Any line's amount can be changed by anyone.
- Price list: 116 services loaded from the owner's file and slab tables (`catalog.tsv`, inserted once
  when the database is created or upgraded; later changes are made in the app). Price text: `20`,
  `1=5, 21=4` (whole quantity at that rate), `25 +5` (first, each extra), `min 15=10, 30=20`.
- Government fee per service (to be filled in by the owner); day summary shows earning without it.
- To confirm with the owner: slab rate applies to the whole quantity (21 B/W = 84, less than 20 =
  100); two-sided quantity counts sheets; internet over 60 minutes repeats the table; "Colour Print /
  Xerox 20" imported hidden as it differs from the slab table.
- Keys on the Billing page: letters search, arrows choose, Enter adds or takes cash, digits and
  + - set the quantity, Esc clears, F2 opens it.
- Receipts: A4 slots filled bottom row first, one per sale, position remembered, so the same sheet
  is fed again; heading edited in Settings. WhatsApp opens `wa.me` with the bill typed. Held bills
  live in memory only. Receipt text is Latin-script only (Hack font); `Sheet::text` in `cw-print`.
- Day summary: any day's cash, UPI and per-service totals, sale list, cancel.
- Customers: name, phone, village, note; search and edit.
- Applications: customer, what for, number, status, due date (late ones marked), fee. "Add to sale"
  marks the fee paid when the sale is saved; cancelling that sale marks it unpaid. Ticking "Fee paid"
  by hand does not add money to the day.
- Owner PIN (Settings): price list, day summary, cancel, PIN and backup folder. Locks after 5 idle
  minutes. Forgotten PIN: create `reset owner pin.txt` in the data folder and restart. It keeps staff
  out of screens only, not out of the files.
- Changed services, customers and applications keep their old values in the `changes` table.
- Records: SQLite `%APPDATA%\ComputerWorld\billing.db`. Sales cannot be edited or deleted
  (database triggers); cancelling only marks them.
- Backup: folder chosen in Settings (Google Drive); a new dated copy at first start of the day and
  on closing. Nothing is overwritten or removed. Restoring is by hand for now.
- Owner's answers: no credit; one PC now, more later on the local network; staff later, with price
  changes, cancelling and day totals for the owner only; customers: name, phone, village, note;
  applications: number, status, due date, fee paid or pending.
- Next: owner's check; restoring a backup from inside the app; several PCs on the local network.
- Later PCs must go through one PC that holds the database, never a shared database file.

**Stage 6 (documents): family tree built 28 Dec, waiting for the owner's check** (`crates/tools/documents`).
Resume builder not started.
- Sidebar Documents: people on the left, live preview on the right. One-family (5 generations) or
  two-sided; English or Kannada headings and relations; 4 themes; Legal, A4, A3; one page.
- ID and death certificate numbers are printed only: not in saved `.tree` files, not in Save PDF, and
  the sheet is not kept for reprinting.
- Fonts from the PC: Kedage, else Nirmala UI, for Kannada (also added as a screen fallback font); Segoe
  UI and Georgia for English. Kedage itself not yet tried.
- `cw-print` gained `fill_rect`, `text_rgb` and `Font::width` (`rustybuzz`, already built by krilla).
- Known: one spouse per person; in two-sided trees my own brothers, sisters and children are not drawn.
- To check: Kannada relation words, fonts, printing on Legal.

**Owner's feedback, 26 Dec (rules for every screen):** preview appears by itself on the right half;
show errors and warnings only, no success messages; the bill panel stays hidden until billing is built;
one-time choices (Ayushman back page) live in Settings. A4 passport fills the page (30) shared between
people; form photo, signature and thumb each keep their picture until saved.

**Owner's requests, 26 Dec evening:** per-file remove on ID cards, passport rotation slider, long
file names (done, waiting for the owner's check). UI redesign: proposal sent, waiting for the OK.

**Branch `billing/split-pay-csv-preview` (29-30 Dec), one change at a time:**
1. Cash + UPI split: built, approved and merged 31 Dec. `split.rs` picks the UPI choices; database
   step 5 adds `sales.upi` (empty on earlier sales). Check on the PC: a small real payment and a receipt.
2. Price list CSV export and import (`csv.rs`, `import.rs`): built, approved and merged 31 Dec.
   Owner only; match by category + name, so a renamed service is added as new. Check on the PC: the file
   dialogs, and saving from Excel as "CSV UTF-8".
3. Full-window framed previews (`cw-ui/preview.rs`) on all tool screens, with page arrows: built,
   approved and merged 31 Dec. Print window preview unchanged.

Merged into main 31 Dec: the price list with IDs and CSV; the card billing screen with shortcuts and
round off (Xerox and B/W print pages share one slab count, colour has its own, flat prices such as
Glossy none); receipts as blocks with a blank bill beside, or sideways strips (Settings).
Merged 1 Jan: clock, two PC timers and shortcut suggestions (owner still to test the alarm on the
shop PC).
Next: stock and resume builder (questions first).

Owner, 31 Dec: duplex stays priced per duplex page and slabs count physical pages (no price change).

**UI redesign (merged into main 29 Dec):** side menu, shared styling and the Billing page are built
and approved and merged 31 Dec of the screenshot; other screens follow one at a time. Cards are
grouped from service names (`groups.rs`): "Name: choice" shares a card. Still needed from the owner:
prices for B/W FS and A3 printing and for two-sided FS and A3 colour (greyed out until priced).
Added 29 Dec on the same branch: rate per page, changeable total, UPI QR, card animation. To test on
the PC: a ₹1 UPI payment with the owner's UPI ID entered in Settings.

Source scripts are kept privately in the Claude Project.
Not checked yet: startup time and RAM on the shop PC.

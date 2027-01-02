# Changelog

## Unreleased
- PDF tools: a "Merge and split" tab to join PDFs, reorder, turn or remove pages, and save one file
  or one file per page. Locked files open with their password.
- Billing search: shortcuts are suggested while typing; Tab fills one in, arrows choose, Enter adds.
- Side menu: date and time, and two PC timers (count up, or down from set minutes with sound and a
  notification). "Stop and bill" adds the internet charge; a part slot costs the next one.
- Receipts: a second format, long sideways strips (6 a sheet), chosen in Settings. In the block format
  a blank bill (date, service, amount, total, signature) prints beside each receipt.
- Billing: Xerox and B/W print pages are added together to pick the quantity slab; colour pages are
  added separately.
- Billing page: equal cards with no popups; up to three price buttons, "›" for more; Home shows most used
  and recent; search by name or price; "25x2" shortcuts; size and duplex buttons on bill lines; round off.
  Right-click takes one away. Settings: type the quantity first (on by default).
- Price list: an editable table; every service has an ID, card, option, priority, shortcut and unit.
  CSV import replaces by ID and lists what it leaves alone; a sample CSV can be downloaded. The app
  brings no services, and earlier ones are cleared once (database step 6, backup first). The bill
  adds the government fee to the shop's fee. Internet rules can end ", then 20" for each later hour.
- Billing: no more light lines across the UPI QR.
- Previews: full window height on the right, framed like a photo; more pages with the corner arrows or the
  arrow keys while the mouse is over the preview.
- Billing: a duplex line reads "a duplex page".
- Price list: Export CSV and Import CSV for Excel (owner only). Import first shows what will be added or
  changed and which rows are wrong; services missing from the file are never deleted.
- Billing: part cash, part UPI. UPI asks only for the shortfall, or the odd amount so round notes go back;
  Cash shows the change and never records short cash. Both parts show in day summary and receipt (database step 5).
- Billing: rate per page on Xerox and Print; the total can be changed (recorded as Discount or Extra);
  UPI shows a QR for the exact amount, recorded on "Payment received" (UPI ID in Settings); cards open smoothly.
- New look: light theme by default with one accent colour, grouped side menu with icons, Windows' Segoe UI.
- Billing page: service cards. Similar services share a card (Xerox, Print, Internet, Aadhaar and so on);
  resting the pointer on a card shows its choices and prices, a click keeps it open.
- Documents: family tree (Vamshavruksha) maker with Kannada names, one-family or two-sided, live
  preview, print, Save PDF and saved tree files.
- Billing page: categories on the left, services as a list, one row per bill item, keyboard keys,
  cash-return calculator, held bills, receipts (4 or 6 per A4, one at a time) and WhatsApp bills.
- Price list: delete a service (asks once more) and restore it later.
- Billing page replaces the sale panel: search, category tabs, most-used first, amounts editable.
- Price list: the shop's rates loaded, with quantity, first-and-extra and per-minute pricing,
  categories and government fees; simpler list with one edit form.
- Billing: day summary with sale list and cancel, customers, application tracker (fee can be added
  to a sale) and an owner PIN.
- Billing, step 1: price list and a sale panel (F2) with cash/UPI, cancel last sale, and daily
  backup copies to a chosen folder.
- ID cards: a dustbin on each file removes just that file.
- Passport photos: rotation slider in degrees; long file names are cut short so Remove stays visible.
- App shell: sidebar, pages, bill panel placeholder, theme and zoom settings.
- Shared theme and widgets in black and white with status colours.
- Settings file, log file and background jobs, with tests.
- Windows build check, which also rejects Rust files outside `crates/*/src`.
- ID cards: Aadhaar A4 batch from password-protected PDFs (test build).
- ID cards: Ayushman, E-Shram, EPIC and Senior Citizen batches.
- ID cards print through the Windows dialog. No input or output folders, source PDFs are never
  moved. Finished sheets are kept 1 day by default (setting) under Recent prints.
- ID cards are drawn directly at 600 DPI (sharper, smaller files) and can be previewed before printing.
- Passport photos: frame each photo with a head guide, four paper layouts, copies per person, direct printing.
- Printing centres the page on the paper and turns it if the paper is the other way round.
- PDF tools: compress PDFs and images to a size limit, convert images to JPG or PNG, images to PDF
  (with printing), PDF to JPG and flat PDF. Originals are never changed.
- Media page: download a video's sound as MP3, cut and join audio, split and join video
  (needs `ffmpeg` and `yt-dlp` on the PC; folder can be set in Settings).
- Photos: form photo, signature and thumb print resizer. Sets exact pixels and a KB range, turns
  paper pure white for signatures and thumb prints.
- Photos: photo sheets (grid, 2x3, Polaroid, stickers) with preview, print and Save PDF.
- Photos: slicer for scanned sheets; saves each photo and signature under a KB limit.
- QR codes: link, WhatsApp, UPI payment, contact card and text, with logo or picture, save and print.
- Print window with page preview, printer choice, copies, colour or black, and printer settings.
- Fixed: paste did not work in text boxes.
- ID card PDFs have clearer names.
- Ayushman back page: can be dropped on the window, is shown once chosen, and the sheet is rebuilt after changing it.
- Previews appear by themselves on the right half; only errors and warnings are shown.
- Bill panel hidden until billing is built. Ayushman back page moved to Settings.
- A4 passport fills the page, shared between people (changeable). Form photo and signature keep their pictures.

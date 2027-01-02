//! Joining, turning and unlocking, with made-up files.

use std::sync::Arc;

use cw_core::jobs::{JobUpdate, spawn};
use cw_print::pages::{PdfFile, Pick, build};
use cw_print::{Area, RasterPdf, Sheet};

fn read(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}.pdf", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

/// A wide page with a black square in its top-left corner.
fn marked() -> Vec<u8> {
    let mut sheet = Sheet::new(200.0, 100.0);
    sheet.new_page();
    sheet.fill_rect(
        Area {
            left: 0.0,
            top: 0.0,
            width: 20.0,
            height: 20.0,
        },
        [0; 3],
    );
    sheet.finish().unwrap()
}

fn run(files: Vec<PdfFile>, picks: Vec<Pick>) -> (Vec<u8>, usize) {
    let files: Vec<_> = files.into_iter().map(Arc::new).collect();
    let job = spawn(move |job| build(&files, &picks, job), || {});
    loop {
        if let Some(JobUpdate::Finished(result)) = job.try_next() {
            return result.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn pick(file: usize, page: usize, turn: u8) -> Pick {
    Pick { file, page, turn }
}

#[test]
fn pages_are_joined_in_the_chosen_order() {
    let files = vec![
        PdfFile::open(marked(), "").unwrap(),
        PdfFile::open(read("aes256-direct"), "TEST1990").unwrap(),
    ];
    let (data, pictures) = run(files, vec![pick(1, 0, 0), pick(0, 0, 0), pick(0, 0, 1)]);
    // Opens without a password.
    let out = RasterPdf::open(data).unwrap();
    assert_eq!(out.page_count(), 3);
    assert_eq!(pictures, 0);
    assert_eq!(out.page_points(1).unwrap(), (200.0, 100.0));
    assert_eq!(out.page_points(2).unwrap(), (100.0, 200.0));
}

#[test]
fn each_turn_moves_the_corner_clockwise() {
    // Where the square should be after 0 to 3 quarter turns: right, bottom.
    let corners = [(false, false), (true, false), (true, true), (false, true)];
    for (turn, (right, bottom)) in corners.into_iter().enumerate() {
        let files = vec![PdfFile::open(marked(), "").unwrap()];
        let (data, _) = run(files, vec![pick(0, 0, turn as u8)]);
        let picture = RasterPdf::open(data).unwrap().page_at_dpi(0, 72.0).unwrap();
        let x = if right { picture.width() - 5 } else { 5 };
        let y = if bottom { picture.height() - 5 } else { 5 };
        assert!(picture.get_pixel(x, y).0[0] < 60, "turn {turn}");
    }
}

/// A blank page with one black stamp, written by hand.
fn stamped() -> Vec<u8> {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[4 0 R]>>",
        "<</Type/Annot/Subtype/Stamp/Rect[20 20 80 80]/AP<</N 5 0 R>>>>",
        "<</Type/XObject/Subtype/Form/BBox[0 0 60 60]/Length 14>>stream\n0 0 60 60 re f\nendstream",
    ];
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{body}\nendobj\n", index + 1);
    }
    let table = out.len();
    out += "xref\n0 6\n0000000000 65535 f \n";
    for offset in offsets {
        out += &format!("{offset:010} 00000 n \n");
    }
    out += &format!("trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n");
    out.into_bytes()
}

#[test]
fn stamps_and_filled_boxes_are_not_lost() {
    let files = vec![PdfFile::open(stamped(), "").unwrap()];
    let (data, pictures) = run(files, vec![pick(0, 0, 0)]);
    assert_eq!(pictures, 1);
    let picture = RasterPdf::open(data).unwrap().page_at_dpi(0, 72.0).unwrap();
    assert!(picture.get_pixel(50, 50).0[0] < 60);
}

#[test]
fn a_locked_file_needs_its_password() {
    assert!(PdfFile::open(read("aes128-indirect"), "").is_err());
}

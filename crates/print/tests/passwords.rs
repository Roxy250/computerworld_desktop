//! Every common kind of password protection, with fake content. `direct` files
//! were written by PyMuPDF and `indirect` ones by qpdf, which store the
//! encryption entry differently.

use cw_print::{Area, Sheet, Source};

const FILES: [&str; 6] = [
    "rc4-direct",
    "rc4-indirect",
    "aes128-direct",
    "aes128-indirect",
    "aes256-direct",
    "aes256-indirect",
];

fn read(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}.pdf", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

const CROP: Area = Area {
    left: 10.0,
    top: 10.0,
    width: 50.0,
    height: 50.0,
};

#[test]
fn protected_files_open_with_the_right_password_only() {
    for name in FILES {
        assert!(Source::open(read(name), "TEST1990").is_ok(), "{name}");
        assert!(Source::open(read(name), "WRONG").is_err(), "{name}");
    }
}

#[test]
fn a_sheet_can_be_built_from_every_kind() {
    let mut sheet = Sheet::new(595.2, 841.92);
    sheet.new_page();
    for name in FILES.into_iter().chain(["plain"]) {
        let source = Source::open(read(name), "TEST1990").unwrap();
        assert!(source.contains(CROP));
        assert!(!source.contains(Area {
            width: 300.0,
            ..CROP
        }));
        sheet.place(&source, CROP, 20.0, 20.0);
    }
    assert!(sheet.finish().unwrap().starts_with(b"%PDF"));
}

#[test]
fn a_broken_file_is_an_error() {
    assert!(Source::open(b"not a pdf".to_vec(), "").is_err());
}

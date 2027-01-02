use std::sync::Arc;

use cw_core::Result;
use image::RgbImage;
use krilla::Document;
use krilla::color::{luma, rgb};
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::TextDirection;

use crate::Area;
use crate::source::{Source, invalid};

enum Item {
    Text {
        font: Font,
        text: String,
        at: (f32, f32),
        size: f32,
        rgb: [u8; 3],
    },
    Fill {
        area: Area,
        rgb: [u8; 3],
    },
    TextUp {
        font: Font,
        text: String,
        at: (f32, f32),
        size: f32,
    },
    Card {
        source: Source,
        crop: Area,
        left: f32,
        top: f32,
    },
    Outline {
        area: Area,
        gray: f32,
        width: f32,
    },
    CutLine {
        top: f32,
        gray: f32,
        width: f32,
        dash: f32,
        gap: f32,
    },
    Picture {
        image: Image,
        area: Area,
    },
    Line {
        from: (f32, f32),
        to: (f32, f32),
        gray: f32,
        width: f32,
    },
}

/// A TrueType font for `Sheet::text`; only the letters used go into the PDF.
#[derive(Clone)]
pub struct Font(krilla::text::Font, Arc<Vec<u8>>);

impl Font {
    pub fn new(data: Vec<u8>) -> Option<Self> {
        let data = Arc::new(data);
        let font = krilla::text::Font::new(data.as_ref().clone().into(), 0)?;
        Some(Self(font, data))
    }

    /// How wide `text` is at `size`, shaped the same way it is printed.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        let Some(face) = rustybuzz::Face::from_slice(&self.1, 0) else {
            return 0.0;
        };
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaped = rustybuzz::shape(&face, &[], buffer);
        let units: i32 = shaped.glyph_positions().iter().map(|g| g.x_advance).sum();
        units as f32 * size / face.units_per_em() as f32
    }
}

/// A picture ready to be placed any number of times; it is stored once.
#[derive(Clone)]
pub struct Picture(pub(crate) Image);

impl Picture {
    pub fn new(picture: &RgbImage) -> Self {
        let mut rgba = Vec::with_capacity(picture.as_raw().len() / 3 * 4);
        for pixel in picture.pixels() {
            rgba.extend_from_slice(&[pixel.0[0], pixel.0[1], pixel.0[2], 255]);
        }
        Self(Image::from_rgba8(rgba, picture.width(), picture.height()))
    }

    /// A PNG file, stored without loss and unpacked only when the PDF is built.
    pub fn png(data: Vec<u8>) -> Result<Self> {
        Image::from_png(data.into(), true)
            .map(Self)
            .map_err(|_| invalid("A picture could not be read; it may be damaged"))
    }

    /// A JPEG file stored as it is, so it is not compressed a second time.
    /// Any camera rotation note inside it is ignored.
    pub fn jpeg(data: Vec<u8>) -> Result<Self> {
        Image::from_jpeg(data.into(), true)
            .map(Self)
            .map_err(|_| invalid("A picture could not be read; it may be damaged"))
    }
}

struct Page {
    size: (f32, f32),
    items: Vec<Item>,
}

/// A new PDF. Pages are the sheet's size unless given their own.
pub struct Sheet {
    width: f32,
    height: f32,
    pages: Vec<Page>,
}

impl Sheet {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            pages: Vec::new(),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Later drawing goes on this page.
    pub fn new_page(&mut self) {
        self.new_page_sized(self.width, self.height);
    }

    /// A new page with its own size in points.
    pub fn new_page_sized(&mut self, width: f32, height: f32) {
        self.pages.push(Page {
            size: (width, height),
            items: Vec::new(),
        });
    }

    fn push(&mut self, item: Item) {
        if let Some(page) = self.pages.last_mut() {
            page.items.push(item);
        }
    }

    /// Places the `crop` part of a source page at full size, with its top-left
    /// corner at (`left`, `top`).
    pub fn place(&mut self, source: &Source, crop: Area, left: f32, top: f32) {
        self.push(Item::Card {
            source: source.clone(),
            crop,
            left,
            top,
        });
    }

    /// An outline centred on the edges of `area`.
    pub fn stroke_rect(&mut self, area: Area, gray: f32, width: f32) {
        self.push(Item::Outline { area, gray, width });
    }

    /// A dashed line across the whole page.
    pub fn cut_line(&mut self, top: f32, gray: f32, width: f32, dash: f32, gap: f32) {
        self.push(Item::CutLine {
            top,
            gray,
            width,
            dash,
            gap,
        });
    }

    /// A picture stored without loss, filling `area`.
    pub fn picture(&mut self, picture: &RgbImage, area: Area) {
        let picture = Picture::new(picture);
        self.place_picture(&picture, area);
    }

    pub fn place_picture(&mut self, picture: &Picture, area: Area) {
        self.push(Item::Picture {
            image: picture.0.clone(),
            area,
        });
    }

    /// A solid straight line.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), gray: f32, width: f32) {
        self.push(Item::Line {
            from,
            to,
            gray,
            width,
        });
    }

    /// One line of black text; `at` is the left end of its baseline.
    pub fn text(&mut self, font: &Font, text: &str, at: (f32, f32), size: f32) {
        self.text_rgb(font, text, at, size, [0; 3]);
    }

    /// Black text turned to read from bottom to top; `at` is where its baseline starts.
    pub fn text_up(&mut self, font: &Font, text: &str, at: (f32, f32), size: f32) {
        self.push(Item::TextUp {
            font: font.clone(),
            text: text.to_owned(),
            at,
            size,
        });
    }

    /// A solid rectangle.
    pub fn fill_rect(&mut self, area: Area, rgb: [u8; 3]) {
        self.push(Item::Fill { area, rgb });
    }

    /// `text` in a colour.
    pub fn text_rgb(&mut self, font: &Font, text: &str, at: (f32, f32), size: f32, rgb: [u8; 3]) {
        self.push(Item::Text {
            font: font.clone(),
            text: text.to_owned(),
            at,
            size,
            rgb,
        });
    }

    /// The finished PDF file.
    pub fn finish(self) -> Result<Vec<u8>> {
        let mut doc = Document::new();
        for Page { size, items } in &self.pages {
            let settings = PageSettings::from_wh(size.0, size.1)
                .ok_or_else(|| invalid("The page size is not valid"))?;
            let mut page = doc.start_page_with(settings);
            let mut surface = page.surface();
            for item in items {
                draw(&mut surface, item, size.0)?;
            }
            surface.finish();
            page.finish();
        }
        doc.finish()
            .map_err(|_| invalid("Could not build the PDF; one of the input files is not usable"))
    }
}

fn solid(rgb_values: [u8; 3]) -> Fill {
    let [r, g, b] = rgb_values;
    Fill {
        paint: rgb::Color::new(r, g, b).into(),
        ..Fill::default()
    }
}

fn rect_path(area: Area) -> Result<Path> {
    let mut path = PathBuilder::new();
    let rect = Rect::from_xywh(area.left, area.top, area.width, area.height)
        .ok_or_else(|| invalid("A layout size is not valid"))?;
    path.push_rect(rect);
    path.finish()
        .ok_or_else(|| invalid("A layout size is not valid"))
}

fn outline(gray: f32, width: f32, dash: Option<(f32, f32)>) -> Stroke {
    // `gray` is 0.0 (black) to 1.0 (white).
    let level = (gray.clamp(0.0, 1.0) * 255.0).round() as u8;
    Stroke {
        paint: luma::Color::new(level).into(),
        width,
        opacity: NormalizedF32::ONE,
        dash: dash.map(|(on, off)| StrokeDash {
            array: vec![on, off],
            offset: 0.0,
        }),
        ..Stroke::default()
    }
}

fn draw(surface: &mut Surface<'_>, item: &Item, page_width: f32) -> Result<()> {
    match item {
        Item::Text {
            font,
            text,
            at,
            size,
            rgb,
        } => {
            surface.set_stroke(None);
            surface.set_fill(Some(solid(*rgb)));
            surface.draw_text(
                Point::from_xy(at.0, at.1),
                font.0.clone(),
                *size,
                text,
                false,
                TextDirection::Auto,
            );
        }
        Item::TextUp {
            font,
            text,
            at,
            size,
        } => {
            surface.set_stroke(None);
            surface.set_fill(Some(solid([0; 3])));
            // A quarter turn about the start of the baseline.
            surface.push_transform(&Transform::from_row(0.0, -1.0, 1.0, 0.0, at.0, at.1));
            surface.draw_text(
                Point::from_xy(0.0, 0.0),
                font.0.clone(),
                *size,
                text,
                false,
                TextDirection::Auto,
            );
            surface.pop();
        }
        Item::Fill { area, rgb } => {
            surface.set_stroke(None);
            surface.set_fill(Some(solid(*rgb)));
            surface.draw_path(&rect_path(*area)?);
        }
        Item::Card {
            source,
            crop,
            left,
            top,
        } => {
            let slot = Area {
                left: *left,
                top: *top,
                ..*crop
            };
            let size = Size::from_wh(source.size.0, source.size.1)
                .ok_or_else(|| invalid("This PDF has no page size"))?;
            surface.push_clip_path(&rect_path(slot)?, &FillRule::NonZero);
            surface.push_transform(&Transform::from_translate(left - crop.left, top - crop.top));
            surface.draw_pdf_page(&source.pdf, size, 0);
            surface.pop();
            surface.pop();
        }
        Item::Outline { area, gray, width } => {
            surface.set_fill(None);
            surface.set_stroke(Some(outline(*gray, *width, None)));
            surface.draw_path(&rect_path(*area)?);
        }
        Item::CutLine {
            top,
            gray,
            width,
            dash,
            gap,
        } => {
            let mut path = PathBuilder::new();
            path.move_to(0.0, *top);
            path.line_to(page_width, *top);
            if let Some(path) = path.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(outline(*gray, *width, Some((*dash, *gap)))));
                surface.draw_path(&path);
            }
        }
        Item::Picture { image, area } => {
            let size = Size::from_wh(area.width, area.height)
                .ok_or_else(|| invalid("A layout size is not valid"))?;
            surface.push_transform(&Transform::from_translate(area.left, area.top));
            surface.draw_image(image.clone(), size);
            surface.pop();
        }
        Item::Line {
            from,
            to,
            gray,
            width,
        } => {
            let mut path = PathBuilder::new();
            path.move_to(from.0, from.1);
            path.line_to(to.0, to.1);
            if let Some(path) = path.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(outline(*gray, *width, None)));
                surface.draw_path(&path);
            }
        }
    }
    Ok(())
}

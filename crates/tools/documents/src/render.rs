//! Turns the typed tree into a printable page.

use chrono::NaiveDate;
use cw_core::{AppError, Result};
use cw_print::{Area, Sheet};

use crate::age::{self, Age};
use crate::fonts::{Fonts, Style};
use crate::layout::{CARD_W, Card, Chart, Unit, family, two_sided};
use crate::model::{Node, Person, Tree};
use crate::words::{self, Language};

const POINTS: f32 = 72.0 / 25.4;

/// Landscape, in millimetres.
pub const PAPERS: [(&str, f32, f32); 3] = [
    ("Legal (21.5 x 34.5 cm)", 345.0, 215.0),
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
];

/// Name, lines, box fill and title colour.
type Theme = (&'static str, [u8; 3], [u8; 3], [u8; 3]);
pub const THEMES: [Theme; 4] = [
    ("Black and white", [40, 40, 40], [255, 255, 255], [0, 0, 0]),
    ("Blue", [30, 80, 140], [238, 245, 253], [20, 55, 105]),
    ("Green", [40, 110, 70], [239, 248, 241], [25, 80, 50]),
    ("Maroon", [130, 40, 50], [253, 242, 242], [100, 20, 35]),
];
const DECEASED_FILL: [u8; 3] = [222, 222, 222];

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Options {
    pub paper: usize,
    pub theme: usize,
    pub language: Language,
    pub ask_id: bool,
    pub ask_death: bool,
    pub hide_digits: bool,
}

/// All but the last four letters and digits become X.
fn mask(value: &str) -> String {
    let total = value.chars().filter(|c| c.is_alphanumeric()).count();
    let keep = if total > 6 {
        4
    } else if total > 3 {
        2
    } else {
        0
    };
    let mut hide = total - keep;
    value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() && hide > 0 {
                hide -= 1;
                'X'
            } else {
                c
            }
        })
        .collect()
}

fn age_line(person: &Person, l: Language, today: NaiveDate) -> String {
    let age = l.pick("Age", "ವಯಸ್ಸು");
    let born = l.pick("DOB", "ಜನನ");
    match age::read(&person.dob, today) {
        Age::Empty => String::new(),
        Age::Years(v) => format!("{age} {v}"),
        Age::Other(v) => format!("{born}: {v}"),
        Age::Born(date) => {
            let mut out = format!("{born}: {}", date.format("%d/%m/%Y"));
            if !person.deceased {
                let (n, months) = age::since(date, today);
                if months {
                    let unit = l.pick("months", "ತಿಂಗಳು");
                    out.push_str(&format!(" ({age} {n} {unit})"));
                } else {
                    out.push_str(&format!(" ({age} {n})"));
                }
            }
            out
        }
    }
}

fn card(person: &Person, relation: &str, options: &Options, today: NaiveDate) -> Card {
    let l = options.language;
    let (wanted, label, number) = if person.deceased {
        (
            options.ask_death,
            l.pick("Death cert. No.", "ಮರಣ ಪ್ರಮಾಣಪತ್ರ ಸಂ."),
            &person.death_certificate,
        )
    } else {
        (
            options.ask_id,
            l.pick("ID No.", "ಗುರುತಿನ ಸಂಖ್ಯೆ"),
            &person.id_number,
        )
    };
    let numbers = if wanted && !number.trim().is_empty() {
        let shown = if options.hide_digits {
            mask(number.trim())
        } else {
            number.trim().to_owned()
        };
        format!("{label}\n{shown}")
    } else {
        String::new()
    };
    let relation = match person.relation.trim() {
        "" => relation,
        typed => typed,
    };
    Card {
        relation: if person.deceased {
            format!("{relation} ({})", l.pick("Late", "ದಿವಂಗತ"))
        } else {
            relation.to_owned()
        },
        name: person.name.trim().to_owned(),
        age: age_line(person, l, today),
        numbers,
        deceased: person.deceased,
    }
}

/// `side` is None for a one-family tree, else whether this is the mother's side
/// together with how far down my parent sits.
fn unit(
    node: &Node,
    depth: usize,
    side: Option<(bool, usize)>,
    options: &Options,
    today: NaiveDate,
) -> Unit {
    let l = options.language;
    let female = node.member.female;
    let relation = match side {
        None => words::descendant(l, depth, female),
        Some((_, parent)) if node.my_parent => words::ancestor(l, parent - depth + 1, female),
        Some((mother, parent)) if depth == parent && parent > 0 => words::uncle(l, mother, female),
        Some((_, parent)) if depth < parent && node.parent_depth().is_some() => {
            words::ancestor(l, parent - depth + 1, female)
        }
        Some(_) => l.pick("Relative", "ಸಂಬಂಧಿ"),
    };
    let spouse_word = match side {
        None => words::spouse(l, depth, node.spouse.female),
        Some((_, parent)) if depth < parent && node.parent_depth().is_some() => {
            words::ancestor(l, parent - depth + 1, node.spouse.female)
        }
        Some(_) => words::spouse(l, 2, node.spouse.female),
    };
    Unit {
        member: card(&node.member, relation, options, today),
        spouse: node
            .married
            .then(|| card(&node.spouse, spouse_word, options, today)),
        children: if node.married {
            node.children
                .iter()
                .map(|c| unit(c, depth + 1, side, options, today))
                .collect()
        } else {
            Vec::new()
        },
        my_parent: side.is_some() && node.my_parent,
    }
}

/// The arrangement that prints largest, and its scale.
fn best(
    tree: &Tree,
    options: &Options,
    area: (f32, f32),
    most: f32,
    today: NaiveDate,
) -> Result<(Chart, f32)> {
    let height = if options.ask_id || options.ask_death {
        30.5
    } else {
        22.5
    };
    let scale = |c: &Chart| (area.0 / c.width).min(area.1 / c.height).min(most);
    if tree.two_sided {
        let side = |node: &Node, mother: bool| {
            let depth = node.parent_depth().ok_or_else(|| {
                AppError::InvalidInput(
                    "Tick \"My father or mother\" for one person on each side".to_owned(),
                )
            })?;
            Ok::<_, AppError>(unit(node, 0, Some((mother, depth)), options, today))
        };
        let me = card(
            &tree.me,
            options.language.pick("Me", "ನಾನು"),
            options,
            today,
        );
        let chart = two_sided(
            &side(&tree.head, false)?,
            &side(&tree.mother_side, true)?,
            me,
            height,
        );
        let s = scale(&chart);
        return Ok((chart, s));
    }
    let head = unit(&tree.head, 0, None, options, today);
    let wide = family(&head, false, height);
    let narrow = family(&head, true, height);
    let (a, b) = (scale(&wide), scale(&narrow));
    // Side by side reads better, so stack only when it clearly helps.
    Ok(if a >= b * 0.88 {
        (wide, a)
    } else {
        (narrow, b)
    })
}

/// Name size that fits the box, on two lines if it must.
fn fit_name(fonts: &Fonts, name: &str, size: f32, room: f32) -> (Vec<String>, f32) {
    let width = fonts.width(name, Style::Bold, size);
    if width <= room {
        return (vec![name.to_owned()], size);
    }
    let split = name
        .match_indices(' ')
        .min_by_key(|(i, _)| (*i as isize - name.len() as isize / 2).abs());
    let lines = match split {
        Some((i, _)) if width > room / 0.8 => vec![name[..i].to_owned(), name[i + 1..].to_owned()],
        _ => vec![name.to_owned()],
    };
    let widest = lines
        .iter()
        .map(|l| fonts.width(l, Style::Bold, size))
        .fold(0.0, f32::max);
    (lines, size * (room / widest).min(1.0))
}

/// The finished one-page PDF.
pub fn pdf(tree: &Tree, options: &Options, fonts: &Fonts, today: NaiveDate) -> Result<Vec<u8>> {
    let l = options.language;
    let (_, page_w, page_h) = PAPERS[options.paper.min(PAPERS.len() - 1)];
    let (_, ink, fill, accent) = THEMES[options.theme.min(THEMES.len() - 1)];
    let zoom = (page_w / 297.0).min(page_h / 210.0);
    let address: Vec<String> = [
        (l.pick("House", "ಮನೆ"), &tree.house),
        (l.pick("Village / Tq", "ಗ್ರಾಮ / ತಾ."), &tree.village),
        (l.pick("Survey No.", "ಸರ್ವೆ ನಂ."), &tree.survey),
    ]
    .iter()
    .filter(|(_, v)| !v.trim().is_empty())
    .map(|(label, v)| format!("{label}: {}", v.trim()))
    .collect();

    let mut sheet = Sheet::new(page_w * POINTS, page_h * POINTS);
    sheet.new_page();
    let middle = page_w / 2.0 * POINTS;
    let mut y = 15.0 * zoom;
    let title = match tree.title.trim() {
        "" => l.pick("FAMILY TREE", "ವಂಶವೃಕ್ಷ"),
        t => t,
    };
    fonts.centred(
        &mut sheet,
        title,
        (middle, y * POINTS),
        Style::Title,
        24.0 * zoom,
        accent,
    );
    for (text, size) in [
        (tree.subtitle.trim().to_owned(), 13.0),
        (address.join("    "), 10.0),
    ] {
        if !text.is_empty() {
            y += 7.0 * zoom;
            fonts.centred(
                &mut sheet,
                &text,
                (middle, y * POINTS),
                Style::Plain,
                size * zoom,
                ink,
            );
        }
    }
    y += 4.0 * zoom;
    sheet.fill_rect(
        Area {
            left: middle - 40.0 * zoom * POINTS,
            top: y * POINTS,
            width: 80.0 * zoom * POINTS,
            height: 0.9,
        },
        accent,
    );
    let top = y + 6.0 * zoom;

    let side = 10.0 * zoom;
    let area = (page_w - 2.0 * side, page_h - top - 14.0 * zoom);
    let (chart, s) = best(tree, options, area, 1.3 * zoom, today)?;
    let left = (page_w - chart.width * s) / 2.0;
    // Chart millimetres to page points.
    let at = |x: f32, y: f32| ((left + x * s) * POINTS, (top + y * s) * POINTS);
    let unit = s * POINTS;

    for &(x, y, w, h) in &chart.lines {
        let (left, top) = at(x, y);
        sheet.fill_rect(
            Area {
                left,
                top,
                width: w * unit,
                height: h * unit,
            },
            ink,
        );
    }
    for (x, y, card) in &chart.cards {
        let (cx, cy) = at(*x, *y);
        let border = 0.4 * unit;
        let outer = Area {
            left: cx,
            top: cy,
            width: CARD_W * unit,
            height: chart.card_height * unit,
        };
        sheet.fill_rect(outer, if card.deceased { [120, 120, 120] } else { ink });
        sheet.fill_rect(
            Area {
                left: cx + border,
                top: cy + border,
                width: outer.width - 2.0 * border,
                height: outer.height - 2.0 * border,
            },
            if card.deceased { DECEASED_FILL } else { fill },
        );
        let mid = cx + outer.width / 2.0;
        let room = (CARD_W - 3.0) * unit;
        let line = |sheet: &mut Sheet, text: &str, mm: f32, style: Style, size: f32| {
            let size = size * s;
            let width = fonts.width(text, style, size);
            let size = size * (room / width).min(1.0);
            fonts.centred(
                sheet,
                text,
                (mid, cy + mm * unit),
                style,
                size,
                [20, 20, 20],
            );
        };
        line(&mut sheet, &card.relation, 4.8, Style::Plain, 7.0);
        let (names, size) = fit_name(fonts, &card.name, 10.0 * s, room);
        let first = if names.len() == 2 { 9.2 } else { 11.5 };
        for (i, name) in names.iter().enumerate() {
            line(
                &mut sheet,
                name,
                first + 4.6 * i as f32,
                Style::Bold,
                size / s,
            );
        }
        line(&mut sheet, &card.age, 19.4, Style::Plain, 7.0);
        for (i, text) in card.numbers.lines().enumerate() {
            line(&mut sheet, text, 24.0 + 4.2 * i as f32, Style::Plain, 7.0);
        }
    }

    let credit = "created by Glen Alen";
    let width = fonts.width(credit, Style::Plain, 7.0);
    let edge = (page_w - 7.0) * POINTS - width / 2.0;
    fonts.centred(
        &mut sheet,
        credit,
        (edge, (page_h - 6.0) * POINTS),
        Style::Plain,
        7.0,
        [195, 195, 195],
    );
    sheet.finish()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::overlaps;

    fn person(name: &str, dob: &str, female: bool) -> Person {
        Person {
            name: name.to_owned(),
            dob: dob.to_owned(),
            female,
            ..Person::default()
        }
    }

    fn couple(member: Person, spouse: &str, children: Vec<Node>) -> Node {
        Node {
            married: true,
            spouse: person(spouse, "40", !member.female),
            member,
            children,
            my_parent: false,
        }
    }

    fn single(name: &str, female: bool) -> Node {
        Node {
            member: person(name, "12", female),
            ..Node::default()
        }
    }

    /// Four generations; the head has five children. Invented people.
    fn sample() -> Tree {
        let mut head = couple(
            person("ಶ್ರೀನಿವಾಸ ಮೂರ್ತಿ", "1940", false),
            "ಲಕ್ಷ್ಮೀದೇವಿ",
            vec![
                couple(
                    person("ರಮೇಶ", "05/03/1965", false),
                    "ಸುಮಿತ್ರಾ",
                    vec![
                        couple(
                            person("ಕಿರಣ್ ಕುಮಾರ್", "1-1-90", false),
                            "ಸ್ಮಿತಾ",
                            vec![single("ಆರವ್", false), single("ಅನನ್ಯ", true)],
                        ),
                        single("ದೀಪಾ", true),
                    ],
                ),
                couple(
                    person("Suresh Kumar", "58", false),
                    "ಗೀತಾ",
                    vec![single("Rahul", false)],
                ),
                couple(
                    person("ಗಾಯತ್ರಿ", "55", true),
                    "ಮಂಜುನಾಥ",
                    vec![single("ಪೂಜಾ", true), single("ಪ್ರಿಯಾಂಕಾ", true)],
                ),
                single("ವೆಂಕಟೇಶ ಪ್ರಸಾದ್ ಹೆಗಡೆ ಕೃಷ್ಣಮೂರ್ತಿ", false),
                single("ಭಾಗ್ಯ", true),
            ],
        );
        head.member.deceased = true;
        head.member.death_certificate = "DC/2019/00123".to_owned();
        head.spouse.id_number = "1234 5678 9012".to_owned();
        Tree {
            house: "12, ಶ್ರೀ ನಿಲಯ".to_owned(),
            village: "ಹೊಸಕೋಟೆ, ಸಾಗರ ತಾ.".to_owned(),
            survey: "45/2".to_owned(),
            head,
            ..Tree::default()
        }
    }

    fn two() -> Tree {
        let side = |a: &str, b: &str, parent: &str, female: bool| {
            let mut mine = couple(person(parent, "60", female), "", Vec::new());
            mine.my_parent = true;
            couple(
                person(a, "1935", false),
                b,
                vec![
                    mine,
                    couple(person("ರವಿ", "55", false), "ರೇಖಾ", vec![single("ನಿಖಿಲ್", false)]),
                    single("ಉಮಾ", true),
                ],
            )
        };
        Tree {
            two_sided: true,
            head: side("ರಾಮಯ್ಯ", "ಸೀತಮ್ಮ", "ರಮೇಶ", false),
            mother_side: side("ನಾರಾಯಣ", "ಪಾರ್ವತಿ", "ಸುಮಿತ್ರಾ", true),
            me: person("ಕಿರಣ್", "01/01/1990", false),
            ..Tree::default()
        }
    }

    #[test]
    fn samples_fit_without_overlaps() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap_or_default();
        let options = Options {
            ask_id: true,
            ask_death: true,
            ..Options::default()
        };
        for tree in [sample(), two()] {
            let (chart, scale) =
                best(&tree, &options, (325.0, 165.0), 1.3, today).unwrap_or_default();
            assert!(!chart.cards.is_empty() && scale > 0.4, "{scale}");
            assert!(!overlaps(&chart));
        }
        // Writes pages to look at, when asked to and fonts exist.
        if let (Ok(folder), Ok(fonts)) = (std::env::var("CW_SAMPLES"), Fonts::load()) {
            let kannada = Options {
                language: Language::Kannada,
                theme: 1,
                ..Options::default()
            };
            for (name, tree, o) in [
                ("family", sample(), options.clone()),
                ("two", two(), kannada),
            ] {
                let data = pdf(&tree, &o, &fonts, today).unwrap_or_default();
                let _ = std::fs::write(format!("{folder}/{name}.pdf"), data);
            }
        }
    }

    #[test]
    fn hides_digits() {
        assert_eq!(mask("1234 5678 9012"), "XXXX XXXX 9012");
    }
}

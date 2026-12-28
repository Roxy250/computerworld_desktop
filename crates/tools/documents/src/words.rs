//! The printed words, in English or Kannada.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Language {
    #[default]
    English,
    Kannada,
}

impl Language {
    pub fn pick(self, english: &'static str, kannada: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Kannada => kannada,
        }
    }
}

/// The word for a descendant `depth` generations below the head of the family.
pub fn descendant(l: Language, depth: usize, female: bool) -> &'static str {
    match (depth, female) {
        (0, _) => l.pick("Head of family", "ಕುಟುಂಬದ ಯಜಮಾನ"),
        (1, false) => l.pick("Son", "ಮಗ"),
        (1, true) => l.pick("Daughter", "ಮಗಳು"),
        (2, false) => l.pick("Grandson", "ಮೊಮ್ಮಗ"),
        (2, true) => l.pick("Granddaughter", "ಮೊಮ್ಮಗಳು"),
        (3, false) => l.pick("Great-grandson", "ಮರಿಮಗ"),
        (3, true) => l.pick("Great-granddaughter", "ಮರಿಮಗಳು"),
        (_, false) => l.pick("Great-great-grandson", "ಗಿರಿಮಗ"),
        (_, true) => l.pick("Great-great-granddaughter", "ಗಿರಿಮಗಳು"),
    }
}

/// The husband or wife of the person at `depth`.
pub fn spouse(l: Language, depth: usize, female: bool) -> &'static str {
    match (depth, female) {
        (0, false) => l.pick("Husband", "ಪತಿ"),
        (0, true) => l.pick("Wife", "ಪತ್ನಿ"),
        (1, false) => l.pick("Son-in-law", "ಅಳಿಯ"),
        (1, true) => l.pick("Daughter-in-law", "ಸೊಸೆ"),
        (_, false) => l.pick("Husband", "ಪತಿ"),
        (_, true) => l.pick("Wife", "ಪತ್ನಿ"),
    }
}

/// My own line, `up` generations above me.
pub fn ancestor(l: Language, up: usize, female: bool) -> &'static str {
    match (up, female) {
        (1, false) => l.pick("Father", "ತಂದೆ"),
        (1, true) => l.pick("Mother", "ತಾಯಿ"),
        (2, false) => l.pick("Grandfather", "ಅಜ್ಜ"),
        (2, true) => l.pick("Grandmother", "ಅಜ್ಜಿ"),
        (_, false) => l.pick("Great-grandfather", "ಮುತ್ತಜ್ಜ"),
        (_, true) => l.pick("Great-grandmother", "ಮುತ್ತಜ್ಜಿ"),
    }
}

/// A brother or sister of my father or mother.
pub fn uncle(l: Language, mothers_side: bool, female: bool) -> &'static str {
    match (mothers_side, female) {
        (false, false) => l.pick("Father's brother", "ತಂದೆಯ ಸಹೋದರ"),
        (false, true) => l.pick("Father's sister", "ತಂದೆಯ ಸಹೋದರಿ"),
        (true, false) => l.pick("Mother's brother", "ತಾಯಿಯ ಸಹೋದರ"),
        (true, true) => l.pick("Mother's sister", "ತಾಯಿಯ ಸಹೋದರಿ"),
    }
}

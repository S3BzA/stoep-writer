//! The languages a project can be written in.

use serde::{Deserialize, Serialize};

use crate::model::Medium;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    English,
    Afrikaans,
    #[serde(rename = "isizulu")]
    IsiZulu,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Afrikaans, Self::IsiZulu];

    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Afrikaans => "Afrikaans",
            Self::IsiZulu => "isiZulu",
        }
    }

    /// How files name it, so that other programs check them in this language.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en-ZA",
            Self::Afrikaans => "af-ZA",
            Self::IsiZulu => "zu-ZA",
        }
    }

    /// Goes above the writer's name on a title page.
    pub fn credit(self, medium: Medium) -> &'static str {
        match (self, medium) {
            (Self::English, Medium::Screenplay) => "Written by",
            (Self::English, _) => "by",
            (Self::Afrikaans, Medium::Screenplay) => "Geskryf deur",
            (Self::Afrikaans, _) => "deur",
            // "By" would have to be joined to the name, so this is "writer".
            (Self::IsiZulu, _) => "Umbhali",
        }
    }

    /// "About 80 000 words", with the number already written out.
    pub fn about_words(self, words: &str) -> String {
        match self {
            Self::English => format!("About {words} words"),
            Self::Afrikaans => format!("Ongeveer {words} woorde"),
            Self::IsiZulu => format!("Cishe amagama angu-{words}"),
        }
    }

    /// Times of day for scene headings.
    pub fn times(self) -> &'static [&'static str] {
        match self {
            Self::English => &["DAY", "NIGHT", "MORNING", "EVENING", "LATER", "CONTINUOUS"],
            Self::Afrikaans => &["DAG", "NAG", "OGGEND", "AAND", "LATER", "DEURLOPEND"],
            Self::IsiZulu => &["EMINI", "EBUSUKU", "EKUSENI", "KUSIHLWA", "KAMUVA"],
        }
    }

    /// Chapter One, Hoofstuk Een, Isahluko 1.
    pub fn chapter(self, n: usize) -> String {
        match self {
            Self::English => format!("Chapter {}", number(n, &ENGLISH, |ten, one| (ten, "-", one))),
            Self::Afrikaans => {
                format!("Hoofstuk {}", number(n, &AFRIKAANS, |ten, one| (one, "-en-", ten)))
            }
            // Numbers in words change with the noun they belong to.
            Self::IsiZulu => format!("Isahluko {n}"),
        }
    }
}

struct Numbers {
    ones: [&'static str; 20],
    tens: [&'static str; 10],
}

const ENGLISH: Numbers = Numbers {
    ones: [
        "Zero",
        "One",
        "Two",
        "Three",
        "Four",
        "Five",
        "Six",
        "Seven",
        "Eight",
        "Nine",
        "Ten",
        "Eleven",
        "Twelve",
        "Thirteen",
        "Fourteen",
        "Fifteen",
        "Sixteen",
        "Seventeen",
        "Eighteen",
        "Nineteen",
    ],
    tens: ["", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety"],
};

const AFRIKAANS: Numbers = Numbers {
    ones: [
        "Nul",
        "Een",
        "Twee",
        "Drie",
        "Vier",
        "Vyf",
        "Ses",
        "Sewe",
        "Agt",
        "Nege",
        "Tien",
        "Elf",
        "Twaalf",
        "Dertien",
        "Veertien",
        "Vyftien",
        "Sestien",
        "Sewentien",
        "Agtien",
        "Negentien",
    ],
    tens: [
        "", "", "Twintig", "Dertig", "Veertig", "Vyftig", "Sestig", "Sewentig", "Tagtig",
        "Negentig",
    ],
};

type Joined = (&'static str, &'static str, &'static str);

/// In words, and in figures once words get unwieldy.
fn number(n: usize, words: &Numbers, join: fn(&'static str, &'static str) -> Joined) -> String {
    match n {
        0..20 => words.ones[n].to_owned(),
        20..100 if n.is_multiple_of(10) => words.tens[n / 10].to_owned(),
        20..100 => {
            let (a, between, b) = join(words.tens[n / 10], words.ones[n % 10]);
            format!("{a}{between}{b}")
        }
        _ => n.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapters_are_numbered_in_words() {
        let names = |l: Language| [1, 20, 42, 101].map(|n| l.chapter(n));
        let english = ["Chapter One", "Chapter Twenty", "Chapter Forty-Two", "Chapter 101"];
        assert_eq!(names(Language::English), english);
        let afrikaans =
            ["Hoofstuk Een", "Hoofstuk Twintig", "Hoofstuk Twee-en-Veertig", "Hoofstuk 101"];
        assert_eq!(names(Language::Afrikaans), afrikaans);
        assert_eq!(names(Language::IsiZulu)[0], "Isahluko 1");
    }
}

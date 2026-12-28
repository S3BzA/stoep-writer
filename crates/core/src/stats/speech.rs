//! Which words are said aloud, going by the quotation marks around them.

use crate::model::{BlockKind, Document};

/// The quotation marks a book uses for speech.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Marks {
    Double,
    Single,
}

/// Whether a mark here can open a quotation: `‘Come in`, and not `don’t`, or
/// `’n` in Afrikaans.
fn opens(chars: &[char], at: usize) -> bool {
    let before = at.checked_sub(1).map(|i| chars[i]);
    let starts = before.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '—' | '–' | '“'));
    let is_article = matches!(chars.get(at + 1), Some('n' | 'N'))
        && chars.get(at + 2).is_none_or(|c| !c.is_alphanumeric());
    starts && !is_article && chars.get(at + 1).is_some_and(|c| !c.is_whitespace())
}

impl Marks {
    /// Whichever starts more quotations.
    pub fn used_in(doc: &Document) -> Self {
        let (mut double, mut single) = (0, 0);
        for block in doc.blocks.iter().filter(|b| b.kind == BlockKind::Paragraph) {
            let chars: Vec<char> = block.chars().iter().map(|ch| ch.c).collect();
            for at in 0..chars.len() {
                match chars[at] {
                    '“' | '"' | '„' | '«' if opens(&chars, at) => double += 1,
                    '‘' | '\'' if opens(&chars, at) => single += 1,
                    _ => {}
                }
            }
        }
        if single > double { Self::Single } else { Self::Double }
    }

    /// For every character, whether it is inside a quotation. One that is
    /// never closed goes on to the end, as it does when somebody speaks for
    /// several paragraphs.
    pub fn spoken(self, chars: &[char]) -> Vec<bool> {
        let mut out = vec![false; chars.len()];
        let mut at = 0;
        while at < chars.len() {
            let is_mark = match self {
                Self::Double => matches!(chars[at], '“' | '"' | '„' | '«'),
                Self::Single => matches!(chars[at], '‘' | '\'') && opens(chars, at),
            };
            if !is_mark {
                at += 1;
                continue;
            }
            let end = match self {
                Self::Double => {
                    let close = chars[at + 1..].iter().position(|c| matches!(c, '”' | '"' | '»'));
                    close.map_or(chars.len(), |n| at + 1 + n)
                }
                Self::Single => close_single(chars, at),
            };
            out[at..end].fill(true);
            at = end + 1;
        }
        out
    }
}

/// Single marks look like apostrophes. Speech ends with one after a comma or
/// a full stop. A word in quotation marks ends with the last one before
/// something else is quoted.
fn close_single(chars: &[char], open: usize) -> usize {
    let mut last = None;
    for at in open + 1..chars.len() {
        if matches!(chars[at], '‘' | '\'') && opens(chars, at) {
            break;
        }
        let ends = chars.get(at + 1).is_none_or(|c| !c.is_alphanumeric());
        if !matches!(chars[at], '’' | '\'') || !ends {
            continue;
        }
        if matches!(chars[at - 1], '.' | ',' | '!' | '?' | '…' | '—' | '–') {
            return at;
        }
        last = Some(at);
    }
    last.unwrap_or(chars.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown;

    fn said(text: &str) -> String {
        let doc = markdown::read(text);
        let marks = Marks::used_in(&doc);
        let mut out = Vec::new();
        for block in &doc.blocks {
            let chars: Vec<char> = block.chars().iter().map(|ch| ch.c).collect();
            let spoken = marks.spoken(&chars);
            let runs: String =
                chars.iter().zip(spoken).map(|(c, on)| if on { *c } else { '|' }).collect();
            out.extend(
                runs.split('|')
                    .map(|run| run.trim_matches(|c: char| !c.is_alphanumeric()).to_owned())
                    .filter(|run| !run.is_empty()),
            );
        }
        out.join(" / ")
    }

    #[test]
    fn double_marks() {
        assert_eq!(said("“You came,” she said. “At last.”"), "You came / At last");
        assert_eq!(said("\"You came,\" she said. \"Good.\""), "You came / Good");
        assert_eq!(said("“It’s Sipho’s ‘plan’,” he said."), "It’s Sipho’s ‘plan");
        assert_eq!(said("“This goes on.\n\n“And on,” he said."), "This goes on / And on");
        assert_eq!(said("Nobody said anything."), "");
    }

    #[test]
    fn single_marks_are_told_from_apostrophes() {
        assert_eq!(said("‘You came,’ she said. ‘Don’t go.’"), "You came / Don’t go");
        assert_eq!(said("‘The boys’ room,’ he said."), "The boys’ room");
        assert_eq!(said("‘Nee,’ sê sy vir ’n man. ‘Kom.’"), "Nee / Kom");
        assert_eq!(said("The so-called ‘plan’ was the boy’s."), "plan");
    }
}

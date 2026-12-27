//! Bold, italic and underline as plain-text markup, shared by Fountain and
//! Markdown. The two differ only in how they underline and wrap lines.

use crate::model::{Ch, Style};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flavour {
    Fountain,
    Markdown,
}

/// Spaces cannot carry a marker of their own (`** bold**` is not valid), so
/// spaces at the edge of a styled run lose the style.
fn settle_spaces(chars: &[Ch]) -> Vec<Ch> {
    let mut out = chars.to_vec();
    let mut i = 0;
    while i < out.len() {
        if !out[i].c.is_whitespace() {
            i += 1;
            continue;
        }
        let end = (i..out.len()).find(|&j| !out[j].c.is_whitespace()).unwrap_or(out.len());
        let left = i.checked_sub(1).map_or(Style::PLAIN, |j| out[j].style);
        let right = out.get(end).map_or(Style::PLAIN, |ch| ch.style);
        for ch in &mut out[i..end] {
            ch.style = left.both(right);
        }
        i = end;
    }
    out
}

pub fn write(chars: &[Ch], flavour: Flavour) -> String {
    let mut out = String::new();
    let mut style = Style::PLAIN;
    let mut switch = |out: &mut String, to: Style| {
        let changed = Style(style.0 ^ to.0);
        let closing_underline = style.has(Style::UNDERLINE) && changed.has(Style::UNDERLINE);
        let opening_underline = to.has(Style::UNDERLINE) && changed.has(Style::UNDERLINE);
        let (open, close) = match flavour {
            Flavour::Fountain => ("_", "_"),
            Flavour::Markdown => ("<u>", "</u>"),
        };
        if closing_underline {
            out.push_str(close);
        }
        out.push_str(match (changed.has(Style::BOLD), changed.has(Style::ITALIC)) {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "*",
            (false, false) => "",
        });
        if opening_underline {
            out.push_str(open);
        }
        style = to;
    };
    for ch in settle_spaces(chars) {
        switch(&mut out, ch.style);
        match ch.c {
            '\n' if flavour == Flavour::Markdown => out.push_str("\\\n"),
            '\\' | '*' | '_' => {
                out.push('\\');
                out.push(ch.c);
            }
            '<' if flavour == Flavour::Markdown => out.push_str("\\<"),
            c => out.push(c),
        }
    }
    switch(&mut out, Style::PLAIN);
    out
}

enum Token {
    Char(char),
    /// A marker and the text it stands for if it turns out to be unpaired.
    Mark(Style),
}

pub fn parse(text: &str, flavour: Flavour) -> Vec<Ch> {
    let src: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    let space_at = |i: Option<usize>| i.and_then(|i| src.get(i)).is_none_or(|c| c.is_whitespace());
    let word_at =
        |i: Option<usize>| i.and_then(|i| src.get(i)).is_some_and(|c| c.is_alphanumeric());
    while i < src.len() {
        let c = src[i];
        let next = src.get(i + 1).copied();
        match c {
            '\\' if next == Some('\n') => {
                tokens.push(Token::Char('\n'));
                i += 2;
            }
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                tokens.push(Token::Char(src[i + 1]));
                i += 2;
            }
            '\n' if flavour == Flavour::Markdown => {
                tokens.push(Token::Char(' '));
                i += 1;
            }
            '*' => {
                let n = src[i..].iter().take_while(|c| **c == '*').count();
                let loose = space_at(i.checked_sub(1)) && space_at(Some(i + n));
                match n {
                    1..=3 if !loose => {
                        tokens.push(Token::Mark(match n {
                            1 => Style::ITALIC,
                            2 => Style::BOLD,
                            _ => Style::BOLD.with(Style::ITALIC),
                        }));
                    }
                    _ => tokens.extend((0..n).map(|_| Token::Char('*'))),
                }
                i += n;
            }
            '_' if flavour == Flavour::Fountain => {
                let loose = space_at(i.checked_sub(1)) && space_at(Some(i + 1));
                tokens.push(if loose { Token::Char('_') } else { Token::Mark(Style::UNDERLINE) });
                i += 1;
            }
            // Other Markdown editors write italics as _this_, but snake_case
            // is not italic.
            '_' => {
                let inside_word = word_at(i.checked_sub(1)) && word_at(Some(i + 1));
                tokens.push(if inside_word {
                    Token::Char('_')
                } else {
                    Token::Mark(Style::ITALIC)
                });
                i += 1;
            }
            '<' if flavour == Flavour::Markdown && src[i..].starts_with(&['<', 'u', '>']) => {
                tokens.push(Token::Mark(Style::UNDERLINE));
                i += 3;
            }
            '<' if flavour == Flavour::Markdown && src[i..].starts_with(&['<', '/', 'u', '>']) => {
                tokens.push(Token::Mark(Style::UNDERLINE));
                i += 4;
            }
            c => {
                tokens.push(Token::Char(c));
                i += 1;
            }
        }
    }

    // A marker without a partner is just a character somebody typed.
    let mut literal: Vec<Style> = vec![Style::PLAIN; tokens.len()];
    for bit in [Style::BOLD, Style::ITALIC, Style::UNDERLINE] {
        let marks: Vec<usize> = tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| matches!(t, Token::Mark(s) if s.has(bit)))
            .map(|(i, _)| i)
            .collect();
        if marks.len() % 2 == 1 {
            literal[marks[marks.len() - 1]].0 |= bit.0;
        }
    }

    let mut out = Vec::new();
    let mut style = Style::PLAIN;
    for (token, literal) in tokens.iter().zip(literal) {
        match token {
            Token::Char(c) => out.push(Ch { c: *c, style }),
            Token::Mark(mark) => {
                style = style.toggled(mark.without(literal));
                let mut put = |s: &str| out.extend(s.chars().map(|c| Ch { c, style }));
                if literal.has(Style::BOLD) {
                    put("**");
                }
                if literal.has(Style::ITALIC) {
                    put("*");
                }
                if literal.has(Style::UNDERLINE) && flavour == Flavour::Fountain {
                    put("_");
                }
            }
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::{plain, to_text};

    /// Text made of awkward characters in random styles.
    pub fn noise(seed: &mut u64, len: usize) -> Vec<Ch> {
        let mut rand = |n: usize| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            (*seed % n as u64) as usize
        };
        let alphabet: Vec<char> = "ab*_\\<>u/#[]().!@~= é—’1".chars().collect();
        let mut style = Style::PLAIN;
        let mut chars: Vec<Ch> = (0..len)
            .map(|_| {
                if rand(4) == 0 {
                    style = Style(rand(8) as u8);
                }
                Ch { c: alphabet[rand(alphabet.len())], style }
            })
            .collect();
        while chars.first().is_some_and(|c| c.c == ' ') {
            chars.remove(0);
        }
        while chars.last().is_some_and(|c| c.c == ' ') {
            chars.pop();
        }
        settle_spaces(&chars)
    }

    #[test]
    fn styled_text_survives_a_round_trip() {
        let mut seed = 42;
        for i in 0..4000 {
            let chars = noise(&mut seed, 1 + i % 24);
            for flavour in [Flavour::Fountain, Flavour::Markdown] {
                let text = write(&chars, flavour);
                assert_eq!(parse(&text, flavour), chars, "{text:?}");
            }
        }
    }

    #[test]
    fn stray_markers_stay_visible() {
        for text in ["5 * 3 = 15", "a* footnote", "two **stars"] {
            assert_eq!(to_text(&parse(text, Flavour::Fountain)), text);
        }
    }

    #[test]
    fn reads_markup_from_other_editors() {
        let chars = parse("an _aside_ in snake_case", Flavour::Markdown);
        assert_eq!(to_text(&chars), "an aside in snake_case");
        assert_eq!(chars[4].style, Style::ITALIC);
        assert_eq!(write(&plain("ok"), Flavour::Markdown), "ok");
    }
}

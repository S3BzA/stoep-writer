//! Typographic niceties applied while typing.

/// What typing `c` should really do: how many characters before the cursor to
/// replace, and what to put there.
#[derive(Debug, PartialEq)]
pub struct Smart {
    pub eat: usize,
    pub insert: char,
}

/// Curly quotes, dashes and ellipses. `before` is the text left of the cursor.
pub fn punctuation(before: &[char], c: char) -> Smart {
    let prev = before.last().copied();
    let opens = prev.is_none_or(|p| {
        p.is_whitespace() || matches!(p, '(' | '[' | '{' | '—' | '–' | '“' | '‘' | '/')
    });
    let plain = |insert| Smart { eat: 0, insert };
    match c {
        '"' => plain(if opens { '“' } else { '”' }),
        '\'' => plain(if opens { '‘' } else { '’' }),
        '-' if prev == Some('-') => Smart { eat: 1, insert: '—' },
        '.' if before.ends_with(&['.', '.']) => Smart { eat: 2, insert: '…' },
        _ => plain(c),
    }
}

/// Words that begin with an apostrophe rather than an opening quote. The
/// Afrikaans article ’n turns up constantly in South African prose.
const APOSTROPHE_WORDS: &[&str] = &["n", "tis", "twas", "em", "til", "cause", "bout", "round"];

/// If the word just finished should start with ’ instead of ‘, returns how far
/// back from the end of `before` that mark sits.
pub fn leading_apostrophe(before: &[char]) -> Option<usize> {
    let word_len = before.iter().rev().take_while(|c| c.is_alphabetic()).count();
    let mark = before.len().checked_sub(word_len + 1)?;
    if before[mark] != '‘' {
        return None;
    }
    let word: String = before[mark + 1..].iter().collect::<String>().to_lowercase();
    APOSTROPHE_WORDS.contains(&word.as_str()).then_some(word_len + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_all(input: &str) -> String {
        let mut out: Vec<char> = Vec::new();
        for c in input.chars() {
            if !c.is_alphabetic()
                && let Some(back) = leading_apostrophe(&out)
            {
                let at = out.len() - back;
                out[at] = '’';
            }
            let s = punctuation(&out, c);
            out.truncate(out.len() - s.eat);
            out.push(s.insert);
        }
        out.into_iter().collect()
    }

    #[test]
    fn quotes_curl_the_right_way() {
        assert_eq!(type_all("'Ja,' she said, \"it's mine.\""), "‘Ja,’ she said, “it’s mine.”");
    }

    #[test]
    fn afrikaans_article_gets_an_apostrophe() {
        assert_eq!(type_all("dis 'n lekker dag"), "dis ’n lekker dag");
        assert_eq!(type_all("'Nee'"), "‘Nee’");
    }

    #[test]
    fn dashes_and_ellipses() {
        assert_eq!(type_all("wait--no..."), "wait—no…");
    }
}

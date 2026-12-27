//! Screenplays as Fountain, the plain-text format other screenwriting
//! software can open.

use crate::markup::{self, Flavour};
use crate::model::{Block, BlockKind, Document, Medium};

/// Fountain has no way to say "this is dialogue" without a character's name
/// above it. Such leftovers are common mid-draft, so they are labelled with a
/// Fountain note, which other apps ignore.
const DIALOGUE_NOTE: &str = "[[stoep:dialogue]]";
/// The same, from before the application was renamed.
const OLD_DIALOGUE_NOTE: &str = "[[scrypted:dialogue]]";

const TITLE_KEYS: [&str; 10] = [
    "title",
    "credit",
    "author",
    "authors",
    "source",
    "notes",
    "draft date",
    "date",
    "contact",
    "copyright",
];

pub struct TitlePage<'a> {
    pub title: &'a str,
    pub author: &'a str,
    pub credit: &'a str,
    pub contact: &'a str,
}

pub fn write(doc: &Document, title: &TitlePage) -> String {
    let mut out = String::new();
    let mut field = |key: &str, value: &str| {
        let value = value.trim();
        if value.is_empty() {
            return;
        }
        if value.contains('\n') {
            out.push_str(&format!("{key}:\n"));
            for line in value.lines() {
                out.push_str(&format!("    {}\n", line.trim()));
            }
        } else {
            out.push_str(&format!("{key}: {value}\n"));
        }
    };
    field("Title", if title.title.trim().is_empty() { "Untitled" } else { title.title });
    field("Credit", title.credit);
    field("Author", title.author);
    field("Contact", title.contact);
    out.push('\n');
    out.push_str(&write_body(&doc.blocks));
    out
}

fn write_body(blocks: &[Block]) -> String {
    use BlockKind::*;
    let blocks: Vec<&Block> = blocks.iter().filter(|b| !b.is_blank()).collect();
    let mut out = String::new();
    let mut prev: Option<BlockKind> = None;
    for (i, block) in blocks.iter().enumerate() {
        let inline = markup::write(&block.display_chars(), Flavour::Fountain);
        let one_line = || inline.replace('\n', " ").trim().to_owned();
        let attached = match (prev, block.kind) {
            (Some(Character | Parenthetical), kind) => kind.is_speech(),
            (Some(Dialogue), Parenthetical) => true,
            _ => false,
        };
        let text = match block.kind {
            Scene => {
                let line = one_line();
                if is_scene_heading(&line) {
                    line
                } else if line.starts_with('.') {
                    // Two full stops in a row would be plain description.
                    format!(".\\{line}")
                } else {
                    format!(".{line}")
                }
            }
            Character => {
                let line = one_line();
                let has_speech = blocks.get(i + 1).is_some_and(|b| b.kind.is_speech());
                let natural = has_speech
                    && !line.starts_with('@')
                    && matches!(&parse(&format!("{line}\nx"))[..], [a, _]
                        if a.kind == Character && a.chars() == block.display_chars());
                if natural { line } else { format!("@{line}") }
            }
            Transition => {
                let line = one_line();
                let natural = !line.starts_with('>')
                    && matches!(parse(&line)[..], [ref a] if a.kind == Transition);
                // A closing < would turn it into centred text.
                let line = line.strip_suffix('<').map_or(line.clone(), |l| format!("{l}\\<"));
                if natural { line } else { format!("> {line}") }
            }
            Parenthetical => format!("({})", one_line()),
            Dialogue => keep_blank_lines(&inline)
                .split('\n')
                .map(|l| {
                    if l.trim_start().starts_with('(') || l.starts_with("[[") {
                        let indent = l.len() - l.trim_start().len();
                        format!("{}\\{}", &l[..indent], &l[indent..])
                    } else {
                        l.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
            _ => {
                let text = keep_blank_lines(&inline);
                let natural = match &parse(&text)[..] {
                    [only] => only.kind == Action && only.text() == block.text(),
                    _ => false,
                };
                if natural { text } else { format!("!{text}") }
            }
        };
        if prev.is_some() {
            out.push_str(if attached { "\n" } else { "\n\n" });
        }
        if block.kind.is_speech() && !attached {
            out.push_str(DIALOGUE_NOTE);
            out.push('\n');
        }
        out.push_str(&text);
        prev = Some(block.kind);
    }
    out.push('\n');
    out
}

/// Two spaces on an otherwise empty line keep a paragraph together.
fn keep_blank_lines(text: &str) -> String {
    text.split('\n')
        .map(|l| if l.trim().is_empty() { "  " } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn is_scene_heading(line: &str) -> bool {
    let upper = line.to_uppercase();
    ["INT", "EXT", "EST", "INT./EXT", "INT/EXT", "EXT./INT", "EXT/INT", "I/E"].iter().any(|p| {
        upper.strip_prefix(p).is_some_and(|rest| rest.starts_with(['.', ' ']) && rest.len() > 1)
    })
}

fn is_upper(line: &str) -> bool {
    line.chars().any(char::is_alphabetic) && !line.chars().any(char::is_lowercase)
}

pub fn read(text: &str) -> Document {
    Document::from_blocks(Medium::Screenplay, parse(text))
}

pub fn parse(text: &str) -> Vec<Block> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    let first = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
    let is_title_page = lines[first]
        .split_once(':')
        .is_some_and(|(key, _)| TITLE_KEYS.contains(&key.trim().to_lowercase().as_str()));
    if is_title_page {
        i = (first..lines.len()).find(|&i| lines[i].trim().is_empty()).unwrap_or(lines.len());
    }

    while i < lines.len() {
        if lines[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let end = (i..lines.len()).find(|&j| lines[j].is_empty()).unwrap_or(lines.len());
        paragraph(&lines[i..end], &mut blocks);
        i = end;
    }
    blocks
}

fn block(kind: BlockKind, text: &str) -> Block {
    Block::styled(kind, markup::parse(text, Flavour::Fountain))
}

fn paragraph(lines: &[&str], out: &mut Vec<Block>) {
    use BlockKind::*;
    let first = lines[0];
    let trimmed = first.trim();
    let rest = &lines[1..];

    if [DIALOGUE_NOTE, OLD_DIALOGUE_NOTE].contains(&trimmed) {
        return speech(rest, out);
    }
    if let Some(text) = first.strip_prefix('!') {
        let mut all = vec![text];
        all.extend(rest);
        return out.push(block(Action, &join(&all)));
    }
    let heading = |kind: BlockKind, text: &str, out: &mut Vec<Block>| {
        out.push(block(kind, text.trim()));
        if !rest.is_empty() {
            out.push(block(Action, &join(rest)));
        }
    };
    if let Some(text) = trimmed.strip_prefix('.')
        && !text.starts_with('.')
        && !text.is_empty()
    {
        return heading(Scene, text, out);
    }
    if let Some(name) = trimmed.strip_prefix('@') {
        out.push(block(Character, name.trim()));
        return speech(rest, out);
    }
    if let Some(text) = trimmed.strip_prefix('>') {
        return match text.strip_suffix('<').filter(|t| !t.ends_with('\\')) {
            Some(centred) => heading(Action, centred, out),
            None => heading(Transition, text, out),
        };
    }
    if is_scene_heading(trimmed) {
        return heading(Scene, trimmed, out);
    }
    if is_upper(trimmed) && !trimmed.starts_with(['(', '#', '=', '[', '~']) {
        if rest.is_empty() && trimmed.ends_with(" TO:") {
            return out.push(block(Transition, trimmed));
        }
        if !rest.is_empty() {
            out.push(block(Character, trimmed.trim_end_matches('^').trim()));
            return speech(rest, out);
        }
    }
    out.push(block(Action, &join(lines)));
}

fn join(lines: &[&str]) -> String {
    lines.iter().map(|l| if l.trim().is_empty() { "" } else { l }).collect::<Vec<_>>().join("\n")
}

fn speech(lines: &[&str], out: &mut Vec<Block>) {
    let mut said: Vec<&str> = Vec::new();
    let flush = |said: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !said.is_empty() {
            out.push(block(BlockKind::Dialogue, &join(said)));
            said.clear();
        }
    };
    for line in lines {
        let inner = line.trim().strip_prefix('(').and_then(|l| l.strip_suffix(')'));
        if let Some(inner) = inner {
            flush(&mut said, out);
            out.push(block(BlockKind::Parenthetical, inner));
        } else {
            said.push(line);
        }
    }
    flush(&mut said, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::tests::noise;
    use BlockKind::*;

    const TITLE: TitlePage = TitlePage { title: "T", author: "A", credit: "", contact: "x\ny" };

    fn shape(blocks: &[Block]) -> Vec<(BlockKind, String)> {
        blocks.iter().map(|b| (b.kind, b.text())).collect()
    }

    #[test]
    fn reads_ordinary_fountain() {
        let blocks = parse(
            "Title: Stoep\nAuthor: Me\n\nFADE IN:\n\nEXT. STOEP - DAY\n\nThe kettle sings.\n\n\
             THANDI (V.O.)\n(softly)\nYou came.\nAt last.\n\nCUT TO:\n\n> FADE OUT.\n\n@McCloud\nHi.\n",
        );
        let expect = [
            (Action, "FADE IN:"),
            (Scene, "EXT. STOEP - DAY"),
            (Action, "The kettle sings."),
            (Character, "THANDI (V.O.)"),
            (Parenthetical, "softly"),
            (Dialogue, "You came.\nAt last."),
            (Transition, "CUT TO:"),
            (Transition, "FADE OUT."),
            (Character, "McCloud"),
            (Dialogue, "Hi."),
        ];
        assert_eq!(shape(&blocks), expect.map(|(k, t)| (k, t.to_owned())));
    }

    #[test]
    fn unusual_drafts_survive() {
        let blocks = vec![
            Block::new(Dialogue, "Nobody is named as saying this."),
            Block::new(Action, "INT. is how this action line starts"),
            Block::new(Action, "BANG!\nThe door."),
            Block::new(Action, "Line\n\nafter a gap"),
            Block::new(Character, "THANDI"),
            Block::new(Action, "She says nothing."),
            Block::new(Character, "JO"),
            Block::new(Dialogue, "(not a parenthetical)"),
            Block::new(Dialogue, "a second paragraph"),
            Block::new(Scene, "SOMEWHERE ELSE"),
            Block::new(Transition, "SMASH CUT<"),
        ];
        let text = write(&Document::from_blocks(Medium::Screenplay, blocks.clone()), &TITLE);
        assert_eq!(shape(&parse(&text)), shape(&blocks), "{text}");
    }

    #[test]
    fn loose_dialogue_from_before_the_rename_is_still_dialogue() {
        let blocks = [Block::new(Action, "Dust."), Block::new(Dialogue, "You came.")];
        let old = write_body(&blocks).replace(DIALOGUE_NOTE, OLD_DIALOGUE_NOTE);
        assert!(old.contains("scrypted"));
        assert_eq!(shape(&parse(&old)), shape(&blocks));
    }

    #[test]
    fn ordinary_scripts_need_no_special_marks() {
        let blocks = vec![
            Block::new(Scene, "int. kitchen - day"),
            Block::new(Character, "thandi"),
            Block::new(Dialogue, "You came."),
            Block::new(Transition, "cut to:"),
        ];
        let text = write_body(&blocks);
        assert_eq!(text, "INT. KITCHEN - DAY\n\nTHANDI\nYou came.\n\nCUT TO:\n");
    }

    #[test]
    fn random_scripts_survive_a_round_trip() {
        let mut seed = 7;
        for round in 0..1500 {
            let blocks: Vec<Block> = (0..1 + round % 7)
                .map(|i| {
                    let kinds = Medium::Screenplay.kinds();
                    let kind = kinds[(seed as usize / 97 + i) % kinds.len()];
                    let b = Block::styled(kind, noise(&mut seed, 3 + round % 13));
                    Block::styled(kind, b.display_chars())
                })
                .filter(|b| !b.is_blank())
                .collect();
            let text =
                write(&Document { medium: Medium::Screenplay, blocks: blocks.clone() }, &TITLE);
            assert_eq!(parse(&text), blocks, "{text}");
        }
    }
}

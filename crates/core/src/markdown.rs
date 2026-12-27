//! Books as Markdown.

use crate::markup::{self, Flavour};
use crate::model::{Block, BlockKind, Document, Medium};

pub fn write(doc: &Document) -> String {
    let mut out = String::new();
    for block in &doc.blocks {
        let text = markup::write(block.chars(), Flavour::Markdown);
        let text = text.trim();
        let heading =
            |marks: &str| format!("{marks} {}", text.replace("\\\n", " ")).trim().to_owned();
        let piece = match block.kind {
            BlockKind::SceneBreak => "* * *".to_owned(),
            BlockKind::Chapter => heading("#"),
            BlockKind::Section => heading("##"),
            _ if block.is_blank() => continue,
            BlockKind::Quote => {
                text.split('\n').map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
            }
            _ => escape_start(text),
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&piece);
        out.push('\n');
    }
    out
}

/// Stops a paragraph from being taken for a heading, quote or list.
fn escape_start(text: &str) -> String {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if text.starts_with(['#', '>', '-', '+']) {
        format!("\\{text}")
    } else if digits > 0 && text[digits..].starts_with(['.', ')']) {
        format!("{}\\{}", &text[..digits], &text[digits..])
    } else {
        text.to_owned()
    }
}

pub fn read(text: &str) -> Document {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut blocks = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.split('\n').chain([""]) {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                paragraph(&lines, &mut blocks);
                lines.clear();
            }
            continue;
        }
        // Headings and breaks stand alone even without blank lines around them.
        if heading(line).is_some() || is_break(line) {
            if !lines.is_empty() {
                paragraph(&lines, &mut blocks);
                lines.clear();
            }
            paragraph(&[line], &mut blocks);
            continue;
        }
        lines.push(line);
    }
    Document::from_blocks(Medium::Novel, blocks)
}

fn heading(line: &str) -> Option<(BlockKind, &str)> {
    let marks = line.chars().take_while(|c| *c == '#').count();
    let rest = &line[marks..];
    if marks == 0 || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some((if marks == 1 { BlockKind::Chapter } else { BlockKind::Section }, rest.trim()))
}

fn is_break(line: &str) -> bool {
    let marks: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && ['*', '-', '_'].iter().any(|m| marks.chars().all(|c| c == *m))
}

fn paragraph(lines: &[&str], out: &mut Vec<Block>) {
    let block = |kind, text: &str| Block::styled(kind, markup::parse(text, Flavour::Markdown));
    if is_break(lines[0]) {
        return out.push(Block::new(BlockKind::SceneBreak, ""));
    }
    if let Some((kind, title)) = heading(lines[0]) {
        return out.push(block(kind, title));
    }
    if lines[0].starts_with('>') {
        let text: Vec<&str> =
            lines.iter().map(|l| l.strip_prefix('>').unwrap_or(l).trim_start()).collect();
        return out.push(block(BlockKind::Quote, &text.join("\n")));
    }
    // Two trailing spaces are the other Markdown way to write a line break.
    let text = lines
        .iter()
        .map(|l| if l.ends_with("  ") { format!("{}\\", l.trim_end()) } else { (*l).to_owned() })
        .collect::<Vec<_>>()
        .join("\n");
    out.push(block(BlockKind::Paragraph, text.trim().trim_end_matches("\\\n")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::tests::noise;

    #[test]
    fn random_books_survive_a_round_trip() {
        let mut seed = 99;
        for round in 0..1500 {
            let blocks: Vec<Block> = (0..1 + round % 7)
                .map(|i| {
                    let kinds = Medium::Novel.kinds();
                    let kind = kinds[(seed as usize / 97 + i) % kinds.len()];
                    match kind {
                        BlockKind::SceneBreak => Block::new(kind, ""),
                        _ => Block::styled(kind, noise(&mut seed, 3 + round % 13)),
                    }
                })
                .filter(|b| b.kind == BlockKind::SceneBreak || !b.is_blank())
                .collect();
            let doc = Document::from_blocks(Medium::Novel, blocks);
            let text = write(&doc);
            let back = read(&text);
            if doc.blocks.iter().all(|b| !b.is_empty() || b.kind == BlockKind::SceneBreak) {
                assert_eq!(back, doc, "{text}");
            }
        }
    }

    #[test]
    fn line_breaks_and_lists_are_kept() {
        let doc = Document::from_blocks(
            Medium::Novel,
            vec![
                Block::new(BlockKind::Quote, "Dear Pa,\nI am well."),
                Block::new(BlockKind::Paragraph, "1. Not a list"),
                Block::new(BlockKind::Paragraph, "- nor this\nor that"),
            ],
        );
        assert_eq!(read(&write(&doc)), doc);
    }

    #[test]
    fn reads_wrapped_markdown() {
        let doc = read("# One\nFirst line\nwraps here.\n\n---\n\n> quoted\n> text\n");
        let got: Vec<_> = doc.blocks.iter().map(|b| (b.kind, b.text())).collect();
        assert_eq!(got[1], (BlockKind::Paragraph, "First line wraps here.".into()));
        assert_eq!(got[2].0, BlockKind::SceneBreak);
        assert_eq!(got[3], (BlockKind::Quote, "quoted text".into()));
    }
}

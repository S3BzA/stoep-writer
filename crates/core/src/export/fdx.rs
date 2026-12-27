//! Final Draft's own format.

use super::{styled_runs, xml};
use crate::model::{Block, BlockKind, Document, Style};
use crate::project::Meta;

fn element(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Scene => "Scene Heading",
        BlockKind::Character => "Character",
        BlockKind::Parenthetical => "Parenthetical",
        BlockKind::Dialogue => "Dialogue",
        BlockKind::Transition => "Transition",
        _ => "Action",
    }
}

fn paragraph(block: &Block) -> String {
    let mut out = format!("    <Paragraph Type=\"{}\">\n", element(block.kind));
    let mut text = |s: &str, style: Style| {
        let names: Vec<&str> =
            [(Style::BOLD, "Bold"), (Style::ITALIC, "Italic"), (Style::UNDERLINE, "Underline")]
                .into_iter()
                .filter(|(s, _)| style.has(*s))
                .map(|(_, name)| name)
                .collect();
        let style = if names.is_empty() {
            String::new()
        } else {
            format!(" Style=\"{}\"", names.join("+"))
        };
        out.push_str(&format!("      <Text{style}>{}</Text>\n", xml(s)));
    };
    let is_paren = block.kind == BlockKind::Parenthetical;
    if is_paren {
        text("(", Style::PLAIN);
    }
    for (s, style) in styled_runs(&block.display_chars()) {
        text(&s, style);
    }
    if is_paren {
        text(")", Style::PLAIN);
    }
    out.push_str("    </Paragraph>\n");
    out
}

pub fn write(doc: &Document, meta: &Meta) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <FinalDraft DocumentType=\"Script\" Template=\"No\" Version=\"5\">\n  <Content>\n",
    );
    for block in doc.blocks.iter().filter(|b| !b.is_blank()) {
        out.push_str(&paragraph(block));
    }
    out.push_str("  </Content>\n  <TitlePage>\n    <Content>\n");
    let mut line = |align: &str, text: &str| {
        out.push_str(&format!(
            "      <Paragraph Alignment=\"{align}\"><Text>{}</Text></Paragraph>\n",
            xml(text)
        ));
    };
    for _ in 0..16 {
        line("Center", "");
    }
    line("Center", &meta.display_title().to_uppercase());
    line("Center", "");
    if !meta.author.is_empty() {
        line("Center", if meta.credit.is_empty() { "Written by" } else { &meta.credit });
        line("Center", "");
        line("Center", &meta.author);
    }
    if !meta.contact.is_empty() {
        for _ in 0..16 {
            line("Left", "");
        }
        for l in meta.contact.lines() {
            line("Left", l);
        }
    }
    out.push_str("    </Content>\n  </TitlePage>\n</FinalDraft>\n");
    out
}

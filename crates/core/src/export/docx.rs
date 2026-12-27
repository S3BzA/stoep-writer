//! Microsoft Word. Written by hand: a document is a handful of XML files in
//! a zip, and this way every paragraph uses a real, editable Word style.

use anyhow::Result;

use super::{has_front, package, styled_runs, xml};
use crate::fonts::{BOOK_FONT, SCRIPT_FONT};
use crate::layout::{CONTD, Config, Paper};
use crate::model::{BlockKind, Ch, Document, Medium, Style, plain};
use crate::project::Meta;

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
                  xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn style_id(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Scene => "SceneHeading",
        BlockKind::Action => "Action",
        BlockKind::Character => "Character",
        BlockKind::Parenthetical => "Parenthetical",
        BlockKind::Dialogue => "Dialogue",
        BlockKind::Transition => "Transition",
        BlockKind::Chapter => "Heading1",
        BlockKind::Section => "Heading2",
        BlockKind::Paragraph => "BodyText",
        BlockKind::Quote => "Quote",
        BlockKind::SceneBreak => "SceneBreak",
        BlockKind::Centred => "Centred",
        BlockKind::RightAligned => "RightAligned",
    }
}

fn runs(chars: &[Ch]) -> String {
    let mut out = String::new();
    for (text, style) in styled_runs(chars) {
        let mut props = String::new();
        for (bit, tag) in [
            (Style::BOLD, "<w:b/>"),
            (Style::ITALIC, "<w:i/>"),
            (Style::UNDERLINE, "<w:u w:val=\"single\"/>"),
        ] {
            if style.has(bit) {
                props.push_str(tag);
            }
        }
        out.push_str("<w:r>");
        if !props.is_empty() {
            out.push_str(&format!("<w:rPr>{props}</w:rPr>"));
        }
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push_str("<w:br/>");
            }
            if !line.is_empty() {
                out.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t>", xml(line)));
            }
        }
        out.push_str("</w:r>");
    }
    out
}

fn paragraph(style: &str, content: &str) -> String {
    format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{content}</w:p>\n")
}

fn text_paragraph(style: &str, text: &str) -> String {
    paragraph(style, &runs(&plain(text)))
}

fn title_page(doc: &Document, meta: &Meta) -> String {
    let mut out = String::new();
    let is_book = doc.medium == Medium::Novel;
    let is_prose = doc.medium == Medium::Prose;
    let contact = |out: &mut String| {
        for (i, line) in meta.contact.lines().enumerate() {
            let style = if i == 0 && !is_book { "ContactTop" } else { "Contact" };
            out.push_str(&text_paragraph(style, line));
        }
    };
    if is_book {
        if !meta.contact.is_empty() {
            out.push_str(&text_paragraph("Contact", &meta.author));
        }
        contact(&mut out);
        let words = format!("About {} words", rounded(doc.word_count()));
        out.push_str(&text_paragraph("Contact", &words));
    }
    let title = meta.display_title();
    let title = if is_prose { title.to_owned() } else { title.to_uppercase() };
    out.push_str(&text_paragraph("Title", &title));
    if !meta.author.is_empty() {
        let credit = match meta.credit.as_str() {
            "" if is_book || is_prose => "by",
            "" => "Written by",
            credit => credit,
        };
        out.push_str(&text_paragraph("Subtitle", credit));
        out.push_str(&text_paragraph("Subtitle", &meta.author));
    }
    if !is_book {
        contact(&mut out);
    }
    // The section ends here, so the story starts on a fresh page 1.
    out
}

/// Word counts on a title page are rounded, as is the custom.
pub fn rounded(words: usize) -> String {
    let step = if words >= 10_000 { 1000 } else { 100 };
    let n = ((words + step / 2) / step * step).max(step.min(words));
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

fn body(doc: &Document) -> String {
    let mut out = String::new();
    let mut above: Option<BlockKind> = None;
    let mut last_speaker = String::new();
    let prose = doc.medium == Medium::Prose;
    for block in &doc.blocks {
        // An untitled chapter still starts a new page.
        if !prose
            && block.is_blank()
            && !matches!(block.kind, BlockKind::SceneBreak | BlockKind::Chapter)
        {
            continue;
        }
        let mut chars = block.display_chars();
        match block.kind {
            BlockKind::SceneBreak => chars = plain("* * *"),
            BlockKind::Parenthetical => {
                chars.splice(0..0, plain("("));
                chars.extend(plain(")"));
            }
            BlockKind::Character => {
                let name = Document::speaker(block);
                if name == last_speaker && !block.display_text().contains("CONT") {
                    chars.extend(plain(&format!(" {CONTD}")));
                }
                last_speaker = name;
            }
            BlockKind::Scene | BlockKind::Transition => last_speaker.clear(),
            _ => {}
        }
        let style = match block.kind {
            BlockKind::Paragraph if !prose && above != Some(BlockKind::Paragraph) => {
                "FirstParagraph"
            }
            kind => style_id(kind),
        };
        out.push_str(&paragraph(style, &runs(&chars)));
        above = Some(block.kind);
    }
    out
}

fn styles(config: &Config) -> String {
    let font = xml(&config.font.name);
    let half_points = (config.font_size * 2.0).round() as u32;
    let mut out = format!(
        "{HEAD}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\" w:eastAsia=\"{font}\"/>\
         <w:sz w:val=\"{half_points}\"/><w:szCs w:val=\"{half_points}\"/><w:lang w:val=\"en-ZA\"/>\
         </w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>\
         </w:pPr></w:pPrDefault></w:docDefaults>\n"
    );
    let mut style = |id: &str, name: &str, paragraph: &str, run: &str| {
        let default = if id == "Normal" { " w:default=\"1\"" } else { "" };
        let based = if id == "Normal" { "" } else { "<w:basedOn w:val=\"Normal\"/>" };
        let run = if run.is_empty() { String::new() } else { format!("<w:rPr>{run}</w:rPr>") };
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\"{default} w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>\
             {based}<w:qFormat/><w:pPr>{paragraph}</w:pPr>{run}</w:style>\n"
        ));
    };
    match config.medium {
        Medium::Screenplay => {
            let line = (config.line_height() * 20.0).round() as u32;
            let spaced = |before: u32| {
                format!(
                    "<w:spacing w:before=\"{before}\" w:after=\"0\" w:line=\"{line}\" w:lineRule=\"exact\"/>"
                )
            };
            let (gap, tight) = (spaced(line), spaced(0));
            let keep = "<w:keepNext/>";
            style("Normal", "Normal", &tight, "");
            style(
                "SceneHeading",
                "Scene Heading",
                &format!("{keep}{gap}<w:outlineLvl w:val=\"0\"/>"),
                "",
            );
            style("Action", "Action", &gap, "");
            style("Character", "Character", &format!("{keep}{gap}<w:ind w:left=\"3168\"/>"), "");
            style(
                "Parenthetical",
                "Parenthetical",
                &format!(
                    "{keep}{tight}<w:ind w:left=\"2304\" w:right=\"2880\" w:hanging=\"144\"/>"
                ),
                "",
            );
            style(
                "Dialogue",
                "Dialogue",
                &format!("{tight}<w:ind w:left=\"1440\" w:right=\"2160\"/>"),
                "",
            );
            style("Transition", "Transition", &format!("{gap}<w:jc w:val=\"right\"/>"), "");
            style(
                "Title",
                "Title",
                "<w:spacing w:before=\"4800\" w:after=\"480\"/><w:jc w:val=\"center\"/>",
                "",
            );
            style(
                "Subtitle",
                "Subtitle",
                "<w:spacing w:before=\"0\" w:after=\"240\"/><w:jc w:val=\"center\"/>",
                "",
            );
            style("Contact", "Contact", &tight, "");
            // Pushes the details towards the foot of the page.
            style("ContactTop", "Contact Top", &spaced(5400), "");
        }
        Medium::Novel | Medium::Prose => {
            let prose = config.medium == Medium::Prose;
            let line = (config.spacing * 240.0).round() as u32;
            let spacing = format!(
                "<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{line}\" w:lineRule=\"auto\"/>"
            );
            let chapter = (config.font_size * 1.4 * 2.0).round() as u32;
            style("Normal", "Normal", "<w:widowControl/>", "");
            if prose {
                let aligned = |to: &str| format!("{spacing}<w:jc w:val=\"{to}\"/>");
                style("BodyText", "Body Text", &spacing, "");
                style("Centred", "Centred", &aligned("center"), "");
                style("RightAligned", "Right Aligned", &aligned("right"), "");
            } else {
                let indented = format!("{spacing}<w:ind w:firstLine=\"720\"/>");
                style("BodyText", "Body Text", &indented, "");
                style("FirstParagraph", "First Paragraph", &spacing, "");
            }
            style(
                "Quote",
                "Quote",
                &format!("{spacing}<w:ind w:left=\"720\" w:right=\"720\"/>"),
                "",
            );
            style(
                "SceneBreak",
                "Scene Break",
                &format!("<w:keepNext/>{spacing}<w:jc w:val=\"center\"/>"),
                "",
            );
            style(
                "Heading1",
                "heading 1",
                match (prose, config.title_pages) {
                    (false, _) => {
                        "<w:keepNext/><w:pageBreakBefore/>\
                         <w:spacing w:before=\"2400\" w:after=\"720\"/>\
                         <w:jc w:val=\"center\"/><w:outlineLvl w:val=\"0\"/>"
                    }
                    (true, true) => {
                        "<w:keepNext/><w:pageBreakBefore/>\
                         <w:spacing w:before=\"0\" w:after=\"180\"/><w:outlineLvl w:val=\"0\"/>"
                    }
                    (true, false) => {
                        "<w:keepNext/><w:spacing w:before=\"360\" w:after=\"180\"/>\
                         <w:outlineLvl w:val=\"0\"/>"
                    }
                },
                &format!("<w:sz w:val=\"{chapter}\"/>"),
            );
            style(
                "Heading2",
                "heading 2",
                "<w:keepNext/><w:spacing w:before=\"480\" w:after=\"120\"/><w:outlineLvl w:val=\"1\"/>",
                "<w:i/>",
            );
            style(
                "Title",
                "Title",
                "<w:spacing w:before=\"4000\" w:after=\"480\"/><w:jc w:val=\"center\"/>",
                &if prose {
                    format!("<w:sz w:val=\"{}\"/>", (config.font_size * 1.8 * 2.0).round())
                } else {
                    String::new()
                },
            );
            style(
                "Subtitle",
                "Subtitle",
                "<w:spacing w:before=\"0\" w:after=\"240\"/><w:jc w:val=\"center\"/>",
                "",
            );
            style("Contact", "Contact", "", "");
            // Pushes the details towards the foot of the page.
            style("ContactTop", "Contact Top", "<w:spacing w:before=\"5400\" w:after=\"0\"/>", "");
        }
    }
    if config.medium == Medium::Prose {
        style("Footer", "footer", "<w:jc w:val=\"center\"/>", "");
    } else {
        style("Header", "header", "<w:jc w:val=\"right\"/>", "");
    }
    out.push_str("</w:styles>");
    out
}

fn section(config: &Config, inner: &str) -> String {
    let (w, h) = match config.paper {
        Paper::A4 => (11906, 16838),
        Paper::Letter => (12240, 15840),
    };
    let (left, right) = match config.medium {
        // Six inches of text on either paper, as on screen, plus a hair so
        // that rounding never pushes the sixtieth letter to the next line.
        Medium::Screenplay => (2160, w - 2160 - 8640 - 30),
        Medium::Novel | Medium::Prose => (1440, 1440),
    };
    format!(
        "<w:sectPr>{inner}<w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1440\" w:right=\"{right}\" \
         w:bottom=\"1440\" w:left=\"{left}\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
         {}</w:sectPr>",
        match config.medium {
            _ if inner.is_empty() => "",
            Medium::Prose => "<w:pgNumType w:start=\"1\"/>",
            _ => "<w:pgNumType w:start=\"1\"/><w:titlePg/>",
        }
    )
}

/// The page number: at the foot of the page in prose, or else at the top.
fn running(config: &Config) -> &'static str {
    if config.medium == Medium::Prose { "footer" } else { "header" }
}

fn header(config: &Config, meta: &Meta) -> String {
    let field = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
                 <w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
                 <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>2</w:t></w:r>\
                 <w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let content = match config.medium {
        Medium::Screenplay => format!("{field}{}", runs(&plain("."))),
        Medium::Novel => {
            let surname = meta.author.split_whitespace().next_back().unwrap_or("");
            let lead: String = [surname, meta.title.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(|s| format!("{s} / "))
                .collect();
            format!("{}{field}", runs(&plain(&lead)))
        }
        Medium::Prose => {
            let number = paragraph("Footer", field);
            return format!("{HEAD}<w:ftr {NS}>{number}</w:ftr>");
        }
    };
    format!("{HEAD}<w:hdr {NS}>{}</w:hdr>", paragraph("Header", &content))
}

/// How Word names the four styles of an embedded font, in the order
/// [`Style::face`] numbers them, with the key each file is scrambled with.
const FACES: [(&str, &str); 4] = [
    ("Regular", "5C3A7E10-4B62-4D18-9F31-0A6B2C8D4E51"),
    ("Bold", "5C3A7E10-4B62-4D18-9F31-0A6B2C8D4E52"),
    ("Italic", "5C3A7E10-4B62-4D18-9F31-0A6B2C8D4E53"),
    ("BoldItalic", "5C3A7E10-4B62-4D18-9F31-0A6B2C8D4E54"),
];

/// The styles to send along with the document. Only the bundled fonts, whose
/// licence allows it; anything else may belong to somebody.
fn embedded(doc: &Document, config: &Config) -> Vec<usize> {
    if ![BOOK_FONT, SCRIPT_FONT].contains(&config.font.name.as_str()) {
        return Vec::new();
    }
    let mut used = [true, false, false, false];
    for block in &doc.blocks {
        for ch in block.chars() {
            used[ch.style.face()] = true;
        }
        // The style for these headings is italic already.
        used[2] |= block.kind == BlockKind::Section;
    }
    (0..4).filter(|i| used[*i]).collect()
}

/// Word wants the first 32 bytes of an embedded font mixed with its key.
fn scramble(font: &[u8], key: &str) -> Vec<u8> {
    let digits: Vec<u8> = key.chars().filter_map(|c| c.to_digit(16)).map(|d| d as u8).collect();
    let key: Vec<u8> = digits.chunks(2).map(|d| d[0] << 4 | d[1]).rev().collect();
    let mut out = font.to_vec();
    for (i, byte) in out.iter_mut().take(32).enumerate() {
        *byte ^= key[i % 16];
    }
    out
}

/// Describes the font, and what to use where it cannot be found.
fn font_table(config: &Config, faces: &[usize]) -> String {
    let font = xml(&config.font.name);
    let (alt, family, pitch) = match config.medium {
        Medium::Screenplay => ("Courier New", "modern", "fixed"),
        Medium::Novel | Medium::Prose => ("Garamond", "roman", "variable"),
    };
    let embeds: String = faces
        .iter()
        .map(|&i| {
            let (name, key) = FACES[i];
            format!("<w:embed{name} r:id=\"rId{}\" w:fontKey=\"{{{key}}}\"/>", i + 1)
        })
        .collect();
    format!(
        "{HEAD}<w:fonts {NS}><w:font w:name=\"{font}\"><w:altName w:val=\"{alt}\"/>\
         <w:family w:val=\"{family}\"/><w:pitch w:val=\"{pitch}\"/>{embeds}</w:font></w:fonts>"
    )
}

pub fn write(doc: &Document, config: &Config, meta: &Meta) -> Result<Vec<u8>> {
    // The first chapter's own page break would leave an empty page behind the
    // title page, but Word ignores it at the start of a section.
    let front = if has_front(doc, meta) {
        let end = format!("<w:p><w:pPr>{}</w:pPr></w:p>\n", section(config, ""));
        title_page(doc, meta) + &end
    } else {
        String::new()
    };
    let running = running(config);
    let body = body(doc);
    let last =
        section(config, &format!("<w:{running}Reference w:type=\"default\" r:id=\"rId3\"/>"));
    let document =
        format!("{HEAD}<w:document {NS}><w:body>\n{front}{body}{last}</w:body></w:document>");
    let core = format!(
        "{HEAD}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title>\
         <dc:creator>{}</dc:creator><dc:language>en-ZA</dc:language></cp:coreProperties>",
        xml(meta.display_title()),
        xml(&meta.author)
    );
    const DOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const WML: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let faces = embedded(doc, config);
    let font_links: String = faces
        .iter()
        .map(|i| {
            format!(
                "<Relationship Id=\"rId{n}\" Type=\"{DOC}/font\" Target=\"fonts/font{n}.odttf\"/>",
                n = i + 1
            )
        })
        .collect();
    let mut files = vec![
        (
            "[Content_Types].xml",
            false,
            format!(
                "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
                 <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
                 <Default Extension=\"odttf\" ContentType=\"application/vnd.openxmlformats-officedocument.obfuscatedFont\"/>\
                 <Override PartName=\"/word/document.xml\" ContentType=\"{WML}.document.main+xml\"/>\
                 <Override PartName=\"/word/styles.xml\" ContentType=\"{WML}.styles+xml\"/>\
                 <Override PartName=\"/word/settings.xml\" ContentType=\"{WML}.settings+xml\"/>\
                 <Override PartName=\"/word/fontTable.xml\" ContentType=\"{WML}.fontTable+xml\"/>\
                 <Override PartName=\"/word/{running}1.xml\" ContentType=\"{WML}.{running}+xml\"/>\
                 <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
                 </Types>"
            ),
        ),
        (
            "_rels/.rels",
            false,
            format!(
                "{HEAD}<Relationships xmlns=\"{PKG}\">\
                 <Relationship Id=\"rId1\" Type=\"{DOC}/officeDocument\" Target=\"word/document.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{PKG}/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
                 </Relationships>"
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            false,
            format!(
                "{HEAD}<Relationships xmlns=\"{PKG}\">\
                 <Relationship Id=\"rId1\" Type=\"{DOC}/styles\" Target=\"styles.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{DOC}/fontTable\" Target=\"fontTable.xml\"/>\
                 <Relationship Id=\"rId3\" Type=\"{DOC}/{running}\" Target=\"{running}1.xml\"/>\
                 <Relationship Id=\"rId4\" Type=\"{DOC}/settings\" Target=\"settings.xml\"/>\
                 </Relationships>"
            ),
        ),
        ("word/document.xml", false, document),
        ("word/styles.xml", false, styles(config)),
        ("word/fontTable.xml", false, font_table(config, &faces)),
        (
            "word/_rels/fontTable.xml.rels",
            false,
            format!("{HEAD}<Relationships xmlns=\"{PKG}\">{font_links}</Relationships>"),
        ),
        (
            "word/settings.xml",
            false,
            format!("{HEAD}<w:settings {NS}><w:embedTrueTypeFonts/></w:settings>"),
        ),
        (&format!("word/{running}1.xml"), false, header(config, meta)),
        ("docProps/core.xml", false, core),
    ]
    .into_iter()
    .map(|(name, stored, text)| (name.to_owned(), stored, text.into_bytes()))
    .collect::<Vec<_>>();
    for i in faces {
        let font = scramble(config.font.faces[i].bytes, FACES[i].1);
        files.push((format!("word/fonts/font{}.odttf", i + 1), false, font));
    }
    package(&files)
}

//! Exports complete sample projects and checks the files that come out. They
//! are left in the target folder, to be opened in Word or an e-reader.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::Arc;

use stoep_core::export::{Format, export};
use stoep_core::fonts::FontSet;
use stoep_core::layout::{BookFormat, Config, Paper};
use stoep_core::model::{Document, Medium};
use stoep_core::project::Meta;
use stoep_core::{fountain, markdown};

fn script() -> (Document, Config, Meta) {
    let mut text = String::from(
        "EXT. KAROO FARMHOUSE - DUSK\n\nDust & wind. A *rusted* bakkie, a **dog** < a gate, and a \
         _sign_.\n\nTHANDI (V.O.)\n(softly)\nYou came. “At last.”\n\nPIETER\nI said I would.\n\n\
         He waits.\n\nPIETER\nDidn’t I?\n\nCUT TO:\n\n",
    );
    for n in 1..60 {
        text.push_str(&format!(
            "INT. ROOM {n} - NIGHT\n\nThe kettle sings. Nobody moves to stop it, and the window \
             rattles in its frame while the storm comes over the koppies.\n\nTHANDI\nHow long have \
             you been standing there without saying anything at all?\n\nPIETER\n(beat)\nLong enough.\n\n",
        ));
    }
    let mut meta = Meta::new("Stoep & Sky", "Thandi Mokoena", Medium::Screenplay);
    meta.contact = "12 Long Street\nCape Town".into();
    (fountain::read(&text), config(Medium::Screenplay, FontSet::script(), &meta), meta)
}

fn novel() -> (Document, Config, Meta) {
    let mut text = String::new();
    for n in 1..5 {
        text.push_str(&format!("# Chapter {n} & on\n\n"));
        for p in 0..14 {
            text.push_str(
                "The wind came over the *koppies* before the rain did, and she knew < better than \
                 anyone > what it carried. “Come inside,” said Pieter, “before it’s **too late**.” \
                 She did not turn; the veld was grey and the light was going, and there was \
                 something she had to finish.\n\n",
            );
            if p == 6 {
                text.push_str("***\n\n");
            }
            if p == 9 {
                text.push_str("> My dear Thandi, by the time you read this I will be in Upington.\n\n## Later\n\n");
            }
        }
    }
    let mut meta = Meta::new("The Long Dry", "Thandi Mokoena", Medium::Novel);
    meta.contact = "12 Long Street\nCape Town".into();
    (markdown::read(&text), config(Medium::Novel, FontSet::book(), &meta), meta)
}

fn prose() -> (Document, Config, Meta) {
    let text = "# Rain & dust\nIt falls  \n  on the *stoep*\n\n\n\u{2003}\u{2003}and stops < here  \n\
                again\n* * *\n<p align=\"center\">in the middle</p>\n<p align=\"right\">T.M.</p>\n\
                > so she said\n\n## Later\nAll day long.\n# Sun\n**Bright**\n";
    let mut meta = Meta::new("Small Weather", "Thandi Mokoena", Medium::Prose);
    meta.contact = "12 Long Street\nCape Town".into();
    let mut config = config(Medium::Prose, FontSet::book(), &meta);
    config.spacing = 1.5;
    (markdown::read_prose(text), config, meta)
}

fn config(medium: Medium, font: FontSet, meta: &Meta) -> Config {
    Config {
        medium,
        paper: Paper::A4,
        format: BookFormat::Manuscript,
        font: Arc::new(font),
        font_size: 12.0,
        spacing: if medium == Medium::Novel { 2.0 } else { 1.0 },
        title_pages: meta.title_pages,
        title: meta.title.clone(),
        author: meta.author.clone(),
    }
}

fn save(name: &str, bytes: &[u8]) {
    std::fs::write(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name), bytes).unwrap();
}

fn unzip(bytes: &[u8]) -> (Vec<String>, HashMap<String, String>) {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut names = Vec::new();
    let mut files = HashMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let name = file.name().unwrap().into_owned();
        names.push(name.clone());
        files.insert(name, text);
    }
    (names, files)
}

/// Parses XML and returns all of its text.
fn text_of(name: &str, xml: &str) -> String {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(xml, options)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    doc.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect()
}

#[test]
fn pdf() {
    for (name, (doc, config, meta)) in
        [("script.pdf", script()), ("novel.pdf", novel()), ("prose.pdf", prose())]
    {
        let bytes = export(Format::Pdf, &doc, &config, &meta).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() < 400_000, "fonts are subset: {} bytes", bytes.len());
        save(name, &bytes);
    }
    let (doc, mut config, meta) = novel();
    config.format = BookFormat::Paperback;
    config.spacing = 1.25;
    config.font_size = 11.0;
    save("paperback.pdf", &export(Format::Pdf, &doc, &config, &meta).unwrap());
}

#[test]
fn word() {
    for (name, (doc, config, meta)) in
        [("script.docx", script()), ("novel.docx", novel()), ("prose.docx", prose())]
    {
        let bytes = export(Format::Docx, &doc, &config, &meta).unwrap();
        save(name, &bytes);
        let (_, files) = unzip(&bytes);
        for (name, xml) in files.iter().filter(|(n, _)| !n.ends_with(".odttf")) {
            text_of(name, xml);
        }
        let text = text_of("document", &files["word/document.xml"]);
        for piece in doc
            .blocks
            .iter()
            .flat_map(|b| b.display_text().lines().map(str::to_owned).collect::<Vec<_>>())
        {
            assert!(text.contains(&piece), "{piece}");
        }
    }
}

#[test]
fn prose_keeps_its_lines() {
    let (doc, mut config, mut meta) = prose();
    let (_, files) = unzip(&export(Format::Docx, &doc, &config, &meta).unwrap());
    let word = &files["word/document.xml"];
    let story = word.split("</w:sectPr></w:pPr></w:p>").nth(1).unwrap();
    assert_eq!(story.matches("<w:p>").count(), doc.blocks.len(), "a paragraph for each line");
    assert!(story.contains("  on the ") && story.contains("\u{2003}\u{2003}and stops"));
    assert!(files.contains_key("word/footer1.xml") && !files.contains_key("word/header1.xml"));

    let bytes = export(Format::Epub, &doc, &config, &meta).unwrap();
    save("prose.epub", &bytes);
    let (_, files) = unzip(&bytes);
    let rain = &files["OEBPS/chapter-001.xhtml"];
    text_of("rain", rain);
    assert!(rain.contains("<p class=\"line\">\u{a0}\u{a0}on the <i>stoep</i></p>"), "{rain}");
    assert_eq!(rain.matches("<p class=\"line\">\u{a0}</p>").count(), 3);
    assert!(rain.contains("<p class=\"line centre\">in the middle</p>"));

    // Without a title page, and with everything on one page.
    let pages = |bytes: Vec<u8>| {
        String::from_utf8_lossy(&bytes).matches("/Type /Page\n").count()
            + String::from_utf8_lossy(&bytes).matches("/Type/Page/").count()
    };
    let with = pages(export(Format::Pdf, &doc, &config, &meta).unwrap());
    (meta.front_page, meta.title_pages, config.title_pages) = (false, false, false);
    let bytes = export(Format::Pdf, &doc, &config, &meta).unwrap();
    save("prose-plain.pdf", &bytes);
    assert_eq!((with, pages(bytes)), (3, 1));
    let bytes = export(Format::Docx, &doc, &config, &meta).unwrap();
    save("prose-plain.docx", &bytes);
    let (_, files) = unzip(&bytes);
    assert!(!files["word/document.xml"].contains("Small Weather"));
}

#[test]
fn final_draft() {
    let (doc, config, meta) = script();
    let bytes = export(Format::Fdx, &doc, &config, &meta).unwrap();
    save("script.fdx", &bytes);
    let xml = String::from_utf8(bytes).unwrap();
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let content = parsed.root_element().first_element_child().unwrap();
    let paragraphs: Vec<(String, String)> = content
        .children()
        .filter(|n| n.has_tag_name("Paragraph"))
        .map(|n| {
            let text = n.children().filter_map(|t| t.text().filter(|_| t.is_element())).collect();
            (n.attribute("Type").unwrap().to_owned(), text)
        })
        .collect();
    let p = |kind: &str, text: &str| (kind.to_owned(), text.to_owned());
    assert_eq!(
        paragraphs[..5],
        [
            p("Scene Heading", "EXT. KAROO FARMHOUSE - DUSK"),
            p("Action", "Dust & wind. A rusted bakkie, a dog < a gate, and a sign."),
            p("Character", "THANDI (V.O.)"),
            p("Parenthetical", "(softly)"),
            p("Dialogue", "You came. “At last.”"),
        ]
    );
}

#[test]
fn epub() {
    let (doc, config, meta) = novel();
    let bytes = export(Format::Epub, &doc, &config, &meta).unwrap();
    save("novel.epub", &bytes);
    assert_eq!(&bytes[38..58], b"application/epub+zip", "readers look for the type right here");
    let (names, files) = unzip(&bytes);
    assert_eq!(names[0], "mimetype");
    for (name, xml) in files.iter().filter(|(n, _)| !n.ends_with(".css") && *n != "mimetype") {
        text_of(name, xml);
    }
    // Everything listed exists, and everything that exists is listed.
    let opf = roxmltree::Document::parse(&files["OEBPS/content.opf"]).unwrap();
    let mut listed: Vec<String> = opf
        .descendants()
        .filter(|n| n.has_tag_name(("http://www.idpf.org/2007/opf", "item")))
        .map(|n| format!("OEBPS/{}", n.attribute("href").unwrap()))
        .collect();
    let mut present: Vec<String> =
        names.iter().filter(|n| n.starts_with("OEBPS/") && !n.ends_with(".opf")).cloned().collect();
    listed.sort();
    present.sort();
    assert_eq!(listed, present);
}

#[test]
fn empty_projects_export_too() {
    for medium in [Medium::Screenplay, Medium::Novel, Medium::Prose] {
        let meta = Meta::new("", "", medium);
        let font = FontSet::default_for(medium);
        let config = config(medium, font, &meta);
        for format in Format::all_for(medium) {
            assert!(!export(*format, &Document::new(medium), &config, &meta).unwrap().is_empty());
        }
    }
}

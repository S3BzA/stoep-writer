//! EPUB 3 e-books, with the older table of contents for older readers.

use std::hash::{DefaultHasher, Hash, Hasher};

use anyhow::Result;
use chrono::Utc;

use super::{package, styled_runs, xml};
use crate::model::{Block, BlockKind, Document, Medium, Style};
use crate::project::Meta;

const CSS: &str = "\
body { margin: 5%; line-height: 1.5; }
h1 { text-align: center; font-weight: normal; margin: 3em 0 2em; page-break-before: always; break-before: page; }
h2 { font-weight: normal; font-style: italic; margin: 2em 0 0.5em; }
p { margin: 0; text-indent: 1.4em; text-align: justify; }
p.first, p.break, .title p { text-indent: 0; }
p.break, .title p { text-align: center; }
p.break { margin: 1.5em 0; }
blockquote { margin: 1em 1.4em; }
blockquote p { text-indent: 0; }
.title { text-align: center; margin-top: 30%; }
h1.line { text-align: left; margin: 1em 0; }
p.line { text-align: left; text-indent: 0; }
p.centre { text-align: center; }
p.right { text-align: right; }
p.quote { margin: 0 1.4em; }
";

struct Chapter {
    title: String,
    html: String,
}

fn inline(block: &Block) -> String {
    let mut out = String::new();
    for (text, style) in styled_runs(block.chars()) {
        let tags: Vec<&str> = [(Style::BOLD, "b"), (Style::ITALIC, "i"), (Style::UNDERLINE, "u")]
            .into_iter()
            .filter(|(bit, _)| style.has(*bit))
            .map(|(_, tag)| tag)
            .collect();
        for tag in &tags {
            out.push_str(&format!("<{tag}>"));
        }
        out.push_str(&xml(&text).replace('\n', "<br/>"));
        for tag in tags.iter().rev() {
            out.push_str(&format!("</{tag}>"));
        }
    }
    out
}

/// A line of prose. Readers close up ordinary spaces, and drop empty lines.
fn line(block: &Block) -> String {
    let class = match block.kind {
        BlockKind::Centred => "line centre",
        BlockKind::RightAligned => "line right",
        BlockKind::Quote => "line quote",
        _ => "line",
    };
    let mut kept = block.clone();
    let mut after_space = true;
    for ch in kept.chars_mut() {
        let space = ch.c == ' ';
        if space && after_space {
            ch.c = '\u{a0}';
        }
        after_space = space;
    }
    let text = if block.is_blank() { "\u{a0}".to_owned() } else { inline(&kept) };
    format!("<p class=\"{class}\">{text}</p>\n")
}

fn chapters(doc: &Document, title: &str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    let mut above: Option<BlockKind> = None;
    let prose = doc.medium == Medium::Prose;
    for block in &doc.blocks {
        // Empty lines before the first title would be a page of nothing.
        if prose && block.is_blank() && out.is_empty() && block.kind != BlockKind::Chapter {
            continue;
        }
        if !prose
            && block.is_blank()
            && !matches!(block.kind, BlockKind::SceneBreak | BlockKind::Chapter)
        {
            continue;
        }
        let text = inline(block);
        if block.kind == BlockKind::Chapter {
            let name = block.text().replace('\n', " ").trim().to_owned();
            let name = if name.is_empty() { format!("{}", out.len() + 1) } else { name };
            let heading = if block.is_blank() { xml(&name) } else { text };
            let class = if prose { " class=\"line\"" } else { "" };
            out.push(Chapter { title: name, html: format!("<h1{class}>{heading}</h1>\n") });
        } else {
            if out.is_empty() {
                out.push(Chapter { title: title.to_owned(), html: String::new() });
            }
            let html = &mut out.last_mut().expect("just added").html;
            html.push_str(&match block.kind {
                BlockKind::Section => format!("<h2>{text}</h2>\n"),
                BlockKind::SceneBreak => "<p class=\"break\">* * *</p>\n".to_owned(),
                _ if prose => line(block),
                BlockKind::Quote => format!("<blockquote><p>{text}</p></blockquote>\n"),
                _ if above == Some(BlockKind::Paragraph) => format!("<p>{text}</p>\n"),
                _ => format!("<p class=\"first\">{text}</p>\n"),
            });
        }
        above = Some(block.kind);
    }
    out
}

fn page(language: &str, title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" \
         lang=\"{language}\" xml:lang=\"{language}\">\n<head><title>{}</title>\
         <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/></head>\n<body>\n{body}</body>\n</html>\n",
        xml(title)
    )
}

/// The same book keeps the same identity, so readers replace the old copy
/// instead of listing it twice.
fn identity(meta: &Meta) -> String {
    let half = |salt: u8| {
        let mut hasher = DefaultHasher::new();
        (salt, meta.display_title(), &meta.author).hash(&mut hasher);
        hasher.finish()
    };
    let (a, b) = (half(0), half(1));
    format!(
        "urn:uuid:{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        b >> 52,
        b & 0xffff_ffff_ffff
    )
}

pub fn write(doc: &Document, meta: &Meta) -> Result<Vec<u8>> {
    let title = meta.display_title();
    let mut chapters = chapters(doc, title);
    if chapters.is_empty() {
        chapters.push(Chapter { title: title.to_owned(), html: "<p></p>\n".to_owned() });
    }
    let id = identity(meta);
    let name = |i: usize| format!("chapter-{:03}", i + 1);

    let mut manifest = String::new();
    let mut spine = String::new();
    let mut toc = String::new();
    let mut points = String::new();
    for (i, chapter) in chapters.iter().enumerate() {
        let (file, label) = (name(i), xml(&chapter.title));
        manifest.push_str(&format!(
            "<item id=\"{file}\" href=\"{file}.xhtml\" media-type=\"application/xhtml+xml\"/>\n"
        ));
        spine.push_str(&format!("<itemref idref=\"{file}\"/>\n"));
        toc.push_str(&format!("<li><a href=\"{file}.xhtml\">{label}</a></li>\n"));
        points.push_str(&format!(
            "<navPoint id=\"n{n}\" playOrder=\"{n}\"><navLabel><text>{label}</text></navLabel>\
             <content src=\"{file}.xhtml\"/></navPoint>\n",
            n = i + 1
        ));
    }
    let language = meta.language().code();
    let creator = if meta.author.is_empty() {
        String::new()
    } else {
        format!("<dc:creator>{}</dc:creator>\n", xml(&meta.author))
    };
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\" xml:lang=\"{language}\">\n\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
         <dc:identifier id=\"id\">{id}</dc:identifier>\n<dc:title>{}</dc:title>\n{creator}\
         <dc:language>{language}</dc:language>\n\
         <meta property=\"dcterms:modified\">{}</meta>\n</metadata>\n<manifest>\n\
         <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n\
         <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n\
         <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n\
         <item id=\"title\" href=\"title.xhtml\" media-type=\"application/xhtml+xml\"/>\n{manifest}</manifest>\n\
         <spine toc=\"ncx\">\n<itemref idref=\"title\"/>\n{spine}</spine>\n</package>\n",
        xml(title),
        Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
    );
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n<head>\
         <meta name=\"dtb:uid\" content=\"{id}\"/></head>\n<docTitle><text>{}</text></docTitle>\n\
         <navMap>\n{points}</navMap>\n</ncx>\n",
        xml(title)
    );
    let nav = page(
        language,
        "Contents",
        &format!("<nav epub:type=\"toc\"><h1>Contents</h1>\n<ol>\n{toc}</ol></nav>\n"),
    );
    let front = page(
        language,
        title,
        &format!(
            "<div class=\"title\"><h1>{}</h1>\n<p>{}</p></div>\n",
            xml(title),
            xml(&meta.author)
        ),
    );
    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
        <rootfiles><rootfile full-path=\"OEBPS/content.opf\" \
        media-type=\"application/oebps-package+xml\"/></rootfiles></container>\n";

    let paths: Vec<String> =
        (0..chapters.len()).map(|i| format!("OEBPS/{}.xhtml", name(i))).collect();
    // The format requires the media type to come first, uncompressed.
    let mut files: Vec<(&str, bool, Vec<u8>)> = vec![
        ("mimetype", true, "application/epub+zip".into()),
        ("META-INF/container.xml", false, container.into()),
        ("OEBPS/content.opf", false, opf.into()),
        ("OEBPS/toc.ncx", false, ncx.into()),
        ("OEBPS/nav.xhtml", false, nav.into()),
        ("OEBPS/style.css", false, CSS.into()),
        ("OEBPS/title.xhtml", false, front.into()),
    ];
    for (path, chapter) in paths.iter().zip(&chapters) {
        files.push((path, false, page(language, &chapter.title, &chapter.html).into()));
    }
    package(&files)
}

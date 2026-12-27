//! Finished files to send to other people.

mod docx;
mod epub;
mod fdx;
mod pdf;

use std::io::{Cursor, Write};

use anyhow::Result;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::layout::Config;
use crate::model::{Ch, Document, Medium, Style};
use crate::project::Meta;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Docx,
    Fdx,
    Epub,
}

impl Format {
    pub fn all_for(medium: Medium) -> &'static [Self] {
        match medium {
            Medium::Screenplay => &[Self::Pdf, Self::Fdx, Self::Docx],
            Medium::Novel | Medium::Prose => &[Self::Pdf, Self::Docx, Self::Epub],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Docx => "Word",
            Self::Fdx => "Final Draft",
            Self::Epub => "EPUB",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Fdx => "fdx",
            Self::Epub => "epub",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Pdf => "Exactly the pages you see, ready to print or send",
            Self::Docx => "For editors and agents who comment in Word",
            Self::Fdx => "For production companies and co-writers",
            Self::Epub => "For reading on a phone or e-reader",
        }
    }
}

pub fn export(format: Format, doc: &Document, config: &Config, meta: &Meta) -> Result<Vec<u8>> {
    match format {
        Format::Pdf => pdf::write(doc, config, meta),
        Format::Docx => docx::write(doc, config, meta),
        Format::Fdx => Ok(fdx::write(doc, meta).into_bytes()),
        Format::Epub => epub::write(doc, meta),
    }
}

/// Whether the title and the author come first, on a page of their own.
fn has_front(doc: &Document, meta: &Meta) -> bool {
    doc.medium != Medium::Prose || meta.front_page
}

/// Escapes text for XML and drops characters XML cannot hold.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\t' => out.push(c),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// Groups characters into stretches of one style.
fn styled_runs(chars: &[Ch]) -> Vec<(String, Style)> {
    let mut runs: Vec<(String, Style)> = Vec::new();
    for ch in chars {
        match runs.last_mut() {
            Some((text, style)) if *style == ch.style => text.push(ch.c),
            _ => runs.push((ch.c.to_string(), ch.style)),
        }
    }
    runs
}

/// Packs files into a zip, the container both Word and EPUB files use. Files
/// marked `true` are stored without compression.
fn package<S: AsRef<str>>(files: &[(S, bool, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, stored, contents) in files {
        let method = if *stored { CompressionMethod::Stored } else { CompressionMethod::Deflated };
        zip.start_file(name.as_ref(), SimpleFileOptions::default().compression_method(method))?;
        zip.write_all(contents)?;
    }
    Ok(zip.finish()?.into_inner())
}

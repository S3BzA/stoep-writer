//! Writing files so that a crash or power cut never loses the old version.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Replaces a file in one step: readers see the old contents or the new,
/// never half of each.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = path.parent().context("the file has no folder")?;
    fs::create_dir_all(dir)?;
    let name = path.file_name().context("the file has no name")?.to_string_lossy();
    let temp = dir.join(format!(".{name}.saving"));
    let result = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.with_context(|| format!("could not save {}", path.display()))
}

/// Turns a title into a name that every operating system accepts.
pub fn safe_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(80).collect();
    let cleaned = cleaned.trim_matches(['.', ' ']).to_owned();
    let stem = cleaned.split('.').next().unwrap_or("").to_uppercase();
    let is_device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    match cleaned.as_str() {
        "" => "Untitled".to_owned(),
        _ if is_device => format!("{cleaned} (project)"),
        _ => cleaned,
    }
}

/// The first of `name`, `name 2`, `name 3`… that is not taken.
pub fn unused(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let path = |n: usize| {
        let number = if n == 1 { String::new() } else { format!(" {n}") };
        dir.join(format!("{name}{number}{extension}"))
    };
    (1..).map(path).find(|p| !p.exists()).expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_become_safe_names() {
        assert_eq!(safe_name("Who? What: \"Why\""), "Who What Why");
        assert_eq!(safe_name("  ...  "), "Untitled");
        assert_eq!(safe_name("con"), "con (project)");
        assert_eq!(safe_name("Die Môre-ster"), "Die Môre-ster");
    }
}

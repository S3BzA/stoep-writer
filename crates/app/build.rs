//! Puts the icon and the version into the Windows program, where Explorer and
//! the taskbar look for them. The linker takes them as a resource file, whose
//! format is short enough to write here:
//! <https://learn.microsoft.com/en-us/windows/win32/menurc/resource-file-formats>

use std::path::Path;
use std::{env, fs};

const ICON: u16 = 3;
const ICON_GROUP: u16 = 14;
const VERSION: u16 = 16;
const SOUTH_AFRICAN_ENGLISH: u16 = 0x1C09;
const UNICODE: u16 = 1200;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let icon = fs::read("../../assets/icon.ico").expect("assets/icon.ico is there");
    let file = Path::new(&env::var("OUT_DIR").unwrap()).join("stoep-writer.res");
    fs::write(&file, resources(&icon)).expect("the output folder can be written to");
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

fn resources(icon: &[u8]) -> Vec<u8> {
    let short = |at: usize| u16::from_le_bytes([icon[at], icon[at + 1]]);
    let long = |at: usize| (u32::from(short(at)) | u32::from(short(at + 2)) << 16) as usize;
    let mut out = Vec::new();
    // Every such file starts with an empty entry.
    entry(&mut out, 0, 0, &[]);
    // The group is the start of the .ico file, except that it names each
    // picture by number instead of saying where in the file it is.
    let count = short(4);
    let mut group = icon[..6].to_vec();
    for n in 1..=count {
        let at = 6 + 16 * (usize::from(n) - 1);
        let (size, start) = (long(at + 8), long(at + 12));
        entry(&mut out, ICON, n, &icon[start..start + size]);
        group.extend(&icon[at..at + 12]);
        group.extend(n.to_le_bytes());
    }
    entry(&mut out, ICON_GROUP, 1, &group);
    entry(&mut out, VERSION, 1, &version());
    out
}

fn entry(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    let language = if kind == 0 { 0 } else { SOUTH_AFRICAN_ENGLISH };
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for short in [0xFFFF, kind, 0xFFFF, name, 0, 0, 0, language, 0, 0, 0, 0] {
        out.extend(short.to_le_bytes());
    }
    out.extend(data);
    pad(out);
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A named part of the version, which holds a value or further parts.
fn part(name: &str, value: &[u8], is_text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let length = if is_text { value.len() / 2 } else { value.len() } as u16;
    let mut out = vec![0, 0];
    out.extend(length.to_le_bytes());
    out.extend(u16::from(is_text).to_le_bytes());
    out.extend(wide(name));
    pad(&mut out);
    out.extend(value);
    for part in inside {
        pad(&mut out);
        out.extend(part);
    }
    let size = out.len() as u16;
    out[..2].copy_from_slice(&size.to_le_bytes());
    out
}

fn version() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let numbers: Vec<u32> = version.split('.').map(|n| n.parse().unwrap()).collect();
    let number = [numbers[0] << 16 | numbers[1], numbers[2] << 16];
    let fixed: Vec<u8> = [
        0xFEEF_04BD,
        0x0001_0000,
        number[0],
        number[1],
        number[0],
        number[1],
        0x3F,
        0,
        0x0004_0004, // For Windows.
        1,           // A program.
        0,
        0,
        0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let texts = [
        ("CompanyName", "Sebastian Guimaraens"),
        ("FileDescription", "Stoep Writer"),
        ("FileVersion", version),
        ("InternalName", "stoep-writer"),
        ("LegalCopyright", "© 2026 Sebastian Guimaraens"),
        ("OriginalFilename", "stoep-writer.exe"),
        ("ProductName", "Stoep Writer"),
        ("ProductVersion", version),
    ]
    .map(|(name, text)| part(name, &wide(text), true, &[]));
    let language = format!("{SOUTH_AFRICAN_ENGLISH:04X}{UNICODE:04X}");
    let table = part(&language, &[], true, &texts);
    let translation: Vec<u8> =
        [SOUTH_AFRICAN_ENGLISH, UNICODE].into_iter().flat_map(u16::to_le_bytes).collect();
    let translation = part("Translation", &translation, false, &[]);
    part(
        "VS_VERSION_INFO",
        &fixed,
        false,
        &[
            part("StringFileInfo", &[], true, &[table]),
            part("VarFileInfo", &[], true, &[translation]),
        ],
    )
}

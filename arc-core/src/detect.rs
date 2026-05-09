use std::io::Read;
use std::path::Path;
use crate::{ArcError, Format};

/// Detect archive format using magic bytes first, file extension as fallback.
pub fn detect_format(path: &Path) -> Result<Format, ArcError> {
    let magic = read_magic(path)?;

    // 1. Magic bytes — reliable, extension-independent
    if let Some(f) = by_magic(&magic) {
        // Refine Gz → TarGz / Bz2 → TarBz2 etc. using extension
        let f = refine_with_ext(f, path);
        return Ok(f);
    }

    // 2. Extension fallback (useful when creating output paths)
    by_extension(path).ok_or(ArcError::DetectionFailed)
}

// Read the first 264 bytes (enough for all magic signatures + TAR ustar at 257).
fn read_magic(path: &Path) -> Result<Vec<u8>, ArcError> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 264];
    let n = f.read(&mut buf)?;
    buf.truncate(n);
    Ok(buf)
}

fn by_magic(b: &[u8]) -> Option<Format> {
    // gzip
    if b.starts_with(&[0x1f, 0x8b]) {
        return Some(Format::Gz);
    }
    // bzip2
    if b.starts_with(b"BZh") {
        return Some(Format::Bz2);
    }
    // xz  — magic: fd 37 7a 58 5a 00
    if b.starts_with(&[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]) {
        return Some(Format::Xz);
    }
    // zstd — frame magic 0xFD2FB528 (little-endian)
    if b.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return Some(Format::Zst);
    }
    // lz4 — frame magic 0x184D2204 (LE)
    if b.starts_with(&[0x04, 0x22, 0x4d, 0x18]) {
        return Some(Format::Lz4);
    }
    // zip (local file header or empty/end-of-central-directory)
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") || b.starts_with(b"PK\x07\x08") {
        return Some(Format::Zip);
    }
    // 7-zip
    if b.starts_with(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]) {
        return Some(Format::SevenZip);
    }
    // RAR (v1.5+ and v5)
    if b.starts_with(b"Rar!\x1a\x07") {
        return Some(Format::Rar);
    }
    // POSIX tar — "ustar" at offset 257
    if b.len() >= 262 && &b[257..262] == b"ustar" {
        return Some(Format::Tar);
    }
    None
}

/// When magic says "this is a Gz stream", the file could be a .tar.gz.
/// Promote single-codec types to compound tarball types based on extension.
fn refine_with_ext(f: Format, path: &Path) -> Format {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match f {
        Format::Gz  if name.ends_with(".tar.gz")  || name.ends_with(".tgz")  => Format::TarGz,
        Format::Bz2 if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") => Format::TarBz2,
        Format::Xz  if name.ends_with(".tar.xz")  || name.ends_with(".txz")  => Format::TarXz,
        Format::Zst if name.ends_with(".tar.zst")                             => Format::TarZst,
        Format::Lz4 if name.ends_with(".tar.lz4")                             => Format::TarLz4,
        other => other,
    }
}

pub fn by_extension(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    
    // Standard extensions
    if      name.ends_with(".tar.gz")  || name.ends_with(".tgz")  { return Some(Format::TarGz);  }
    else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") { return Some(Format::TarBz2); }
    else if name.ends_with(".tar.xz")  || name.ends_with(".txz")  { return Some(Format::TarXz);  }
    else if name.ends_with(".tar.zst")                            { return Some(Format::TarZst); }
    else if name.ends_with(".tar.lz4")                            { return Some(Format::TarLz4); }
    else if name.ends_with(".tar")                                { return Some(Format::Tar);    }
    else if name.ends_with(".zip")                                { return Some(Format::Zip);    }
    else if name.ends_with(".7z")                                 { return Some(Format::SevenZip); }
    else if name.ends_with(".rar") || name.contains(".part") && name.ends_with(".rar") { return Some(Format::Rar); }
    else if name.ends_with(".gz")                                 { return Some(Format::Gz);     }
    else if name.ends_with(".bz2")                                { return Some(Format::Bz2);    }
    else if name.ends_with(".xz")                                 { return Some(Format::Xz);     }
    else if name.ends_with(".zst")                                { return Some(Format::Zst);    }
    else if name.ends_with(".lz4")                                { return Some(Format::Lz4);    }

    // Split archives (.r00, .z01, .001)
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        let ext = ext.to_ascii_lowercase();
        if ext.len() >= 3 {
            if ext.starts_with('r') && ext[1..].chars().all(|c| c.is_ascii_digit()) {
                return Some(Format::Rar);
            }
            if ext.starts_with('z') && ext[1..].chars().all(|c| c.is_ascii_digit()) {
                return Some(Format::Zip);
            }
            if ext.chars().all(|c| c.is_ascii_digit()) {
                // Numbered splits (.001) are usually 7-Zip or RAR. We'll default to 7-Zip.
                return Some(Format::SevenZip);
            }
        }
    }
    None
}


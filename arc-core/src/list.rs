use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use bzip2::read::BzDecoder;
use flate2::read::GzDecoder;
use xz2::read::XzDecoder;

use crate::{ArcError, Format};

/// Metadata for one entry inside an archive.
#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub name:            String,
    pub size:            u64,
    pub compressed_size: Option<u64>,
    pub is_dir:          bool,
    /// Unix mtime (seconds since epoch), if available.
    pub modified:        Option<u64>,
}

/// Return a listing of every entry in the archive.
pub fn list_archive(source: &Path, format: &Format) -> Result<Vec<ArchiveEntry>, ArcError> {
    match format {
        Format::TarGz    => list_tar(GzDecoder::new(BufReader::new(File::open(source)?))),
        Format::TarBz2   => list_tar(BzDecoder::new(BufReader::new(File::open(source)?))),
        Format::TarXz    => list_tar(XzDecoder::new(BufReader::new(File::open(source)?))),
        Format::TarZst   => {
            let dec = zstd::Decoder::new(BufReader::new(File::open(source)?))?;
            list_tar(dec)
        }
        Format::TarLz4   => {
            use lz4_flex::frame::FrameDecoder;
            list_tar(FrameDecoder::new(BufReader::new(File::open(source)?)))
        }
        Format::Tar      => list_tar(BufReader::new(File::open(source)?)),
        Format::Zip      => list_zip(source),
        Format::Gz | Format::Bz2 | Format::Xz | Format::Zst | Format::Lz4 => {
            // Single-stream — show the stream as one synthetic entry
            let meta = std::fs::metadata(source)?;
            Ok(vec![ArchiveEntry {
                name:            source.file_stem()
                               .unwrap_or(source.as_os_str())
                               .to_string_lossy()
                               .to_string(),
                size:            meta.len(),
                compressed_size: Some(meta.len()),
                is_dir:          false,
                modified:        None,
            }])
        }
        Format::Rar      => list_rar(source),
        _ => Err(ArcError::UnsupportedFormat(format!("Listing {} is not supported", format))),
    }
}

fn list_tar<R: std::io::Read>(reader: R) -> Result<Vec<ArchiveEntry>, ArcError> {
    let mut archive = tar::Archive::new(reader);
    let mut entries = Vec::new();

    for entry in archive.entries()? {
        let entry = entry?;
        let header = entry.header();
        entries.push(ArchiveEntry {
            name:            entry.path()?.to_string_lossy().to_string(),
            size:            header.size().unwrap_or(0),
            compressed_size: None, // tar doesn't store this
            is_dir:          header.entry_type().is_dir(),
            modified:        header.mtime().ok(),
        });
    }
    Ok(entries)
}

fn list_zip(source: &Path) -> Result<Vec<ArchiveEntry>, ArcError> {
    use zip::ZipArchive;
    let f = File::open(source)?;
    let mut zip = ZipArchive::new(f)?;
    let mut entries = Vec::new();

    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        entries.push(ArchiveEntry {
            name:            file.name().to_string(),
            size:            file.size(),
            compressed_size: Some(file.compressed_size()),
            is_dir:          file.is_dir(),
            modified:        None,
        });
    }
    Ok(entries)
}

fn list_rar(source: &Path) -> Result<Vec<ArchiveEntry>, ArcError> {
    use std::process::Command;

    let output = Command::new("unrar")
        .arg("v")
        .arg("-c-")
        .arg("-p-")
        .arg(source)
        .output()
        .map_err(|e| ArcError::Other(format!("Failed to execute unrar: {}", e)))?;

    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(ArcError::Other(format!("unrar failed: {}", err_msg)));
    }

    let out_str = String::from_utf8_lossy(&output.stdout);
    let mut entries = Vec::new();
    
    let lines: Vec<&str> = out_str.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].starts_with("-----------") {
            i += 1;
            break;
        }
        i += 1;
    }
    
    while i < lines.len() {
        if lines[i].starts_with("-----------") {
            break; // end of list
        }
        let name_line = lines[i].trim();
        if name_line.is_empty() {
            i += 1;
            continue;
        }
        
        i += 1;
        if i >= lines.len() { break; }
        
        let stats_line = lines[i].trim();
        let parts: Vec<&str> = stats_line.split_whitespace().collect();
        if parts.len() >= 6 {
            let size: u64 = parts[0].parse().unwrap_or(0);
            let compressed_size: u64 = parts[1].parse().unwrap_or(0);
            let attr = parts[5];
            let is_dir = attr.contains('D');
            
            entries.push(ArchiveEntry {
                name: name_line.to_string(),
                size,
                compressed_size: Some(compressed_size),
                is_dir,
                modified: None,
            });
        } else {
            entries.push(ArchiveEntry {
                name: name_line.to_string(),
                size: 0,
                compressed_size: None,
                is_dir: name_line.ends_with('/'),
                modified: None,
            });
        }
        i += 1;
    }

    Ok(entries)
}

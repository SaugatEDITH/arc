use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use bzip2::Compression as Bz2Level;
use bzip2::write::BzEncoder;
use flate2::Compression as GzLevel;
use flate2::write::GzEncoder;
use xz2::write::XzEncoder;

use crate::{ArcError, Format, ProgressCallback, ProgressEvent};

// ── Public options struct ────────────────────────────────────

pub struct CompressOptions {
    /// Target format — determines the codec used.
    pub format: Format,
    /// Compression level 1–9 (meaning varies per codec; 6 is a safe default).
    pub level: u32,
    /// Where the finished archive is written.
    pub output: PathBuf,
    /// Files and/or directories to include.
    pub sources: Vec<PathBuf>,
    /// Optional live progress callback.
    pub on_progress: Option<ProgressCallback>,
    /// Password for encrypted formats (zip AES, future 7z).
    pub password: Option<String>,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            format:      Format::TarGz,
            level:       6,
            output:      PathBuf::new(),
            sources:     Vec::new(),
            on_progress: None,
            password:    None,
        }
    }
}

// ── Entry point ──────────────────────────────────────────────

pub fn compress(opts: CompressOptions) -> Result<(), ArcError> {
    if opts.sources.is_empty() {
        return Err(ArcError::Other("No source files specified".into()));
    }
    if !opts.format.can_write() {
        return Err(ArcError::UnsupportedFormat(format!(
            "Writing {} archives is not supported",
            opts.format
        )));
    }

    // Ensure parent directory exists
    if let Some(parent) = opts.output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    match opts.format {
        Format::TarGz  => compress_tar_gz(&opts),
        Format::TarBz2 => compress_tar_bz2(&opts),
        Format::TarXz  => compress_tar_xz(&opts),
        Format::TarZst => compress_tar_zst(&opts),
        Format::TarLz4 => compress_tar_lz4(&opts),
        Format::Tar    => compress_tar_plain(&opts),
        Format::Zip    => compress_zip(&opts),
        Format::Gz     => compress_single_gz(&opts),
        Format::Bz2    => compress_single_bz2(&opts),
        Format::Xz     => compress_single_xz(&opts),
        Format::Zst    => compress_single_zst(&opts),
        Format::Lz4    => compress_single_lz4(&opts),
        _ => unreachable!("can_write() already filtered these out"),
    }
}

// ── Tar + codec helpers ──────────────────────────────────────

// ── Tar + codec helpers ──────────────────────────────────────

fn append_to_tar<W: Write>(
    tar: &mut tar::Builder<W>,
    opts: &CompressOptions,
) -> Result<(), ArcError> {
    use walkdir::WalkDir;

    // First count files for total if progress is enabled
    let mut total_files = 0;
    if opts.on_progress.is_some() {
        for src in &opts.sources {
            if src.is_file() {
                total_files += 1;
            } else if src.is_dir() {
                total_files += WalkDir::new(src).into_iter().filter_map(|e| e.ok()).filter(|e| e.path().is_file()).count() as u64;
            }
        }
        if let Some(cb) = &opts.on_progress {
            cb(ProgressEvent::Started { total_files });
        }
    }

    let mut current_idx = 0;

    for src in &opts.sources {
        if src.is_file() {
            let name = src.file_name().unwrap_or(src.as_os_str());
            
            if let Some(cb) = &opts.on_progress {
                current_idx += 1;
                cb(ProgressEvent::File {
                    name: name.to_string_lossy().to_string(),
                    index: current_idx,
                    total: total_files,
                    bytes_done: 0,
                    bytes_total: 0,
                });
            }
            tar.append_path_with_name(src, name)?;
        } else if src.is_dir() {
            let _base_name = src.file_name().unwrap_or(src.as_os_str());
            let base_path = src.parent().unwrap_or(Path::new(""));

            for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
                let p = entry.path();
                let rel_path = p.strip_prefix(base_path).unwrap_or(p);

                if p.is_file() {
                    if let Some(cb) = &opts.on_progress {
                        current_idx += 1;
                        cb(ProgressEvent::File {
                            name: rel_path.to_string_lossy().to_string(),
                            index: current_idx,
                            total: total_files,
                            bytes_done: 0,
                            bytes_total: 0,
                        });
                    }
                    tar.append_path_with_name(p, rel_path)?;
                } else if p.is_dir() {
                    tar.append_dir(rel_path, p)?;
                }
            }
        }
    }
    
    if let Some(cb) = &opts.on_progress {
        cb(ProgressEvent::Finished { total_bytes: 0, elapsed_secs: 0.0 });
    }
    
    Ok(())
}

fn compress_tar_gz(opts: &CompressOptions) -> Result<(), ArcError> {
    let out = BufWriter::new(File::create(&opts.output)?);
    let gz  = GzEncoder::new(out, GzLevel::new(opts.level.min(9)));
    let mut tar = tar::Builder::new(gz);
    append_to_tar(&mut tar, opts)?;
    tar.into_inner()?.finish()?;
    Ok(())
}

fn compress_tar_bz2(opts: &CompressOptions) -> Result<(), ArcError> {
    let out = BufWriter::new(File::create(&opts.output)?);
    let bz  = BzEncoder::new(out, Bz2Level::new(opts.level.min(9)));
    let mut tar = tar::Builder::new(bz);
    append_to_tar(&mut tar, opts)?;
    tar.into_inner()?.finish()?;
    Ok(())
}

fn compress_tar_xz(opts: &CompressOptions) -> Result<(), ArcError> {
    let out = BufWriter::new(File::create(&opts.output)?);
    let xz  = XzEncoder::new(out, opts.level.min(9));
    let mut tar = tar::Builder::new(xz);
    append_to_tar(&mut tar, opts)?;
    tar.into_inner()?.finish()?;
    Ok(())
}

fn compress_tar_zst(opts: &CompressOptions) -> Result<(), ArcError> {
    let out  = BufWriter::new(File::create(&opts.output)?);
    let enc  = zstd::Encoder::new(out, opts.level as i32)?;
    let mut tar = tar::Builder::new(enc.auto_finish());
    append_to_tar(&mut tar, opts)?;
    tar.finish()?;
    Ok(())
}

fn compress_tar_lz4(opts: &CompressOptions) -> Result<(), ArcError> {
    use lz4_flex::frame::FrameEncoder;
    let out = BufWriter::new(File::create(&opts.output)?);
    let lz4 = FrameEncoder::new(out);
    let mut tar = tar::Builder::new(lz4);
    append_to_tar(&mut tar, opts)?;
    tar.into_inner()?.finish()?;
    Ok(())
}

fn compress_tar_plain(opts: &CompressOptions) -> Result<(), ArcError> {
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut tar = tar::Builder::new(out);
    append_to_tar(&mut tar, opts)?;
    tar.finish()?;
    Ok(())
}

// ── Zip ──────────────────────────────────────────────────────

fn compress_zip(opts: &CompressOptions) -> Result<(), ArcError> {
    use zip::write::{FileOptions, ZipWriter};
    use zip::CompressionMethod;

    let out = BufWriter::new(File::create(&opts.output)?);
    let mut zip = ZipWriter::new(out);

    let file_opts = FileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(opts.level.min(9) as i32));

    use walkdir::WalkDir;

    let mut total_files = 0;
    if opts.on_progress.is_some() {
        for src in &opts.sources {
            if src.is_file() {
                total_files += 1;
            } else if src.is_dir() {
                total_files += WalkDir::new(src).into_iter().filter_map(|e| e.ok()).filter(|e| e.path().is_file()).count() as u64;
            }
        }
        if let Some(cb) = &opts.on_progress {
            cb(ProgressEvent::Started { total_files });
        }
    }

    let mut current_idx = 0;

    for src in &opts.sources {
        if src.is_file() {
            let name = src.file_name().unwrap_or(src.as_os_str());
            
            if let Some(cb) = &opts.on_progress {
                current_idx += 1;
                cb(ProgressEvent::File {
                    name: name.to_string_lossy().to_string(),
                    index: current_idx,
                    total: total_files,
                    bytes_done: 0,
                    bytes_total: 0,
                });
            }
            zip.start_file(name.to_string_lossy(), file_opts)?;
            io::copy(&mut File::open(src)?, &mut zip)?;
        } else if src.is_dir() {
            let _base_name = src.file_name().unwrap_or(src.as_os_str());
            let base_path = src.parent().unwrap_or(Path::new(""));

            for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
                let p = entry.path();
                let rel_path = p.strip_prefix(base_path).unwrap_or(p);

                if p.is_file() {
                    if let Some(cb) = &opts.on_progress {
                        current_idx += 1;
                        cb(ProgressEvent::File {
                            name: rel_path.to_string_lossy().to_string(),
                            index: current_idx,
                            total: total_files,
                            bytes_done: 0,
                            bytes_total: 0,
                        });
                    }
                    zip.start_file(rel_path.to_string_lossy(), file_opts)?;
                    io::copy(&mut File::open(p)?, &mut zip)?;
                } else if p.is_dir() {
                    zip.add_directory(format!("{}/", rel_path.to_string_lossy()), file_opts)?;
                }
            }
        }
    }

    if let Some(cb) = &opts.on_progress {
        cb(ProgressEvent::Finished { total_bytes: 0, elapsed_secs: 0.0 });
    }

    zip.finish()?;
    Ok(())
}

// ── Single-stream codecs ─────────────────────────────────────

fn single_source<'a>(opts: &'a CompressOptions) -> Result<&'a Path, ArcError> {
    opts.sources
        .first()
        .map(|p| p.as_path())
        .ok_or_else(|| ArcError::Other("Need exactly one source file for single-stream formats".into()))
}

fn compress_single_gz(opts: &CompressOptions) -> Result<(), ArcError> {
    let src = single_source(opts)?;
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut enc = GzEncoder::new(out, GzLevel::new(opts.level.min(9)));
    io::copy(&mut File::open(src)?, &mut enc)?;
    enc.finish()?;
    Ok(())
}

fn compress_single_bz2(opts: &CompressOptions) -> Result<(), ArcError> {
    let src = single_source(opts)?;
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut enc = BzEncoder::new(out, Bz2Level::new(opts.level.min(9)));
    io::copy(&mut File::open(src)?, &mut enc)?;
    enc.finish()?;
    Ok(())
}

fn compress_single_xz(opts: &CompressOptions) -> Result<(), ArcError> {
    let src = single_source(opts)?;
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut enc = XzEncoder::new(out, opts.level.min(9));
    io::copy(&mut File::open(src)?, &mut enc)?;
    enc.finish()?;
    Ok(())
}

fn compress_single_zst(opts: &CompressOptions) -> Result<(), ArcError> {
    let src = single_source(opts)?;
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut enc = zstd::Encoder::new(out, opts.level as i32)?;
    io::copy(&mut File::open(src)?, &mut enc)?;
    enc.finish()?;
    Ok(())
}

fn compress_single_lz4(opts: &CompressOptions) -> Result<(), ArcError> {
    use lz4_flex::frame::FrameEncoder;
    let src = single_source(opts)?;
    let out = BufWriter::new(File::create(&opts.output)?);
    let mut enc = FrameEncoder::new(out);
    io::copy(&mut File::open(src)?, &mut enc)?;
    enc.finish()?;
    Ok(())
}

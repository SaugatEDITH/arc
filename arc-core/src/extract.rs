use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::PathBuf;

use bzip2::read::BzDecoder;
use flate2::read::GzDecoder;
use xz2::read::XzDecoder;

use crate::{ArcError, Format, ProgressCallback, ProgressEvent, ConflictAction, ConflictCallback};

// ── Public options struct ────────────────────────────────────

pub struct ExtractOptions {
    /// Format to decode (usually from detect_format).
    pub format: Format,
    /// Archive file to read.
    pub source: PathBuf,
    /// Directory to extract into (created if absent).
    pub dest: PathBuf,
    /// Optional live progress callback.
    pub on_progress: Option<ProgressCallback>,
    /// Password for encrypted archives.
    pub password: Option<String>,
    /// Optional specific files to extract. If None, extract everything.
    pub targets: Option<Vec<String>>,
    /// Optional callback invoked when a file conflict occurs.
    pub on_conflict: Option<ConflictCallback>,
}

pub struct ExtractFileOptions {
    pub format: Format,
    pub source: PathBuf,
    pub dest: PathBuf,
    pub target_file: String,
    pub password: Option<String>,
}

pub fn extract_file(opts: ExtractFileOptions) -> Result<(), ArcError> {
    fs::create_dir_all(&opts.dest)?;
    match opts.format {
        Format::Zip => extract_file_zip(&opts),
        Format::TarGz | Format::TarBz2 | Format::TarXz | Format::TarZst | Format::TarLz4 | Format::Tar => extract_file_tar(&opts),
        Format::Rar => extract_file_rar(&opts),
        _ => Err(ArcError::UnsupportedFormat("Single file extraction not yet supported for this format".into())),
    }
}


// ── Entry point ──────────────────────────────────────────────

pub fn extract(opts: ExtractOptions) -> Result<(), ArcError> {
    fs::create_dir_all(&opts.dest)?;

    match opts.format {
        Format::TarGz  => extract_tar_gz(&opts),
        Format::TarBz2 => extract_tar_bz2(&opts),
        Format::TarXz  => extract_tar_xz(&opts),
        Format::TarZst => extract_tar_zst(&opts),
        Format::TarLz4 => extract_tar_lz4(&opts),
        Format::Tar    => extract_tar_plain(&opts),
        Format::Zip    => extract_zip(&opts),
        Format::Gz     => extract_single_gz(&opts),
        Format::Bz2    => extract_single_bz2(&opts),
        Format::Xz     => extract_single_xz(&opts),
        Format::Zst    => extract_single_zst(&opts),
        Format::Lz4    => extract_single_lz4(&opts),
        Format::Rar    => extract_rar(&opts),
        Format::SevenZip => Err(ArcError::UnsupportedFormat(
            "7z write support coming soon (install p7zip-full for now)".into()
        )),
    }
}

// ── Helpers ───────────────────────────────────────────────────

/// Given a path like `/dest/foo/bar.txt`, if it already exists return
/// `/dest/foo/bar(1).txt`, `/dest/foo/bar(2).txt`, etc. until a free name is found.
fn unique_path(path: &std::path::Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| std::path::Path::new(""));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();

    for n in 1u32.. {
        let candidate = parent.join(format!("{}({}){}", stem, n, ext));
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf() // fallback (unreachable in practice)
}

// ── Tar + codec helpers ──────────────────────────────────────

fn unpack_tar_with_progress<R: std::io::Read>(tar: &mut tar::Archive<R>, opts: &ExtractOptions) -> Result<(), ArcError> {
    let start = std::time::Instant::now();

    if let Some(cb) = &opts.on_progress {
        cb(ProgressEvent::Started { total_files: 0 }); // total_files is hard to know in advance for tar
    }

    let mut current_idx = 0u64;
    let mut total_bytes = 0u64;
    let mut renamed = 0u64;
    let mut skipped = 0u64;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().to_string();

        // If specific targets are requested, skip others
        if let Some(targets) = &opts.targets {
            if !targets.contains(&path) {
                continue;
            }
        }

        current_idx += 1;
        let entry_size = entry.size();
        total_bytes += entry_size;

        let is_dir = entry.header().entry_type().is_dir();
        let out_path = opts.dest.join(&path);

        // Check for conflicts
        let final_path = if out_path.exists() && !is_dir {
            let action = if let Some(cb) = &opts.on_conflict {
                cb(&path)
            } else {
                ConflictAction::Replace // Default if no callback
            };

            match action {
                ConflictAction::Replace => Some(out_path.clone()),
                ConflictAction::KeepBoth => {
                    let renamed_path = unique_path(&out_path);
                    renamed += 1;
                    let display_name = renamed_path.strip_prefix(&opts.dest)
                        .unwrap_or(&renamed_path)
                        .to_string_lossy()
                        .to_string();
                    if let Some(cb) = &opts.on_progress {
                        cb(ProgressEvent::File {
                            name: format!("{} → {}", path, display_name),
                            index: current_idx,
                            total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(0),
                            bytes_done: total_bytes,
                            bytes_total: 0,
                        });
                    }
                    Some(renamed_path)
                }
                ConflictAction::Skip => {
                    skipped += 1;
                    if let Some(cb) = &opts.on_progress {
                        cb(ProgressEvent::File {
                            name: format!("[skipped] {}", path),
                            index: current_idx,
                            total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(0),
                            bytes_done: total_bytes,
                            bytes_total: 0,
                        });
                    }
                    None
                }
            }
        } else {
            if let Some(cb) = &opts.on_progress {
                cb(ProgressEvent::File {
                    name: path.clone(),
                    index: current_idx,
                    total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(0),
                    bytes_done: total_bytes,
                    bytes_total: 0,
                });
            }
            Some(out_path.clone())
        };

        match final_path {
            Some(dest_path) => {
                // Determine if we need to manually extract or can use unpack_in
                // unpack_in uses the original relative path inside the entry, so we can only use it
                // if we are NOT renaming.
                if dest_path == out_path {
                    entry.unpack_in(&opts.dest)?;
                } else {
                    if let Some(parent) = dest_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let mut out_file = File::create(&dest_path)?;
                    io::copy(&mut entry, &mut out_file)?;
                }
            }
            None => {
                // Skipped, do nothing
            }
        }
    }

    if let Some(cb) = &opts.on_progress {
        if renamed > 0 || skipped > 0 {
            cb(ProgressEvent::Warning(format!("{} renamed, {} skipped due to conflicts", renamed, skipped)));
        }
        cb(ProgressEvent::Finished { total_bytes, elapsed_secs: start.elapsed().as_secs_f64() });
    }

    Ok(())
}

fn extract_tar_gz(opts: &ExtractOptions) -> Result<(), ArcError> {
    let f = BufReader::new(File::open(&opts.source)?);
    let mut tar = tar::Archive::new(GzDecoder::new(f));
    unpack_tar_with_progress(&mut tar, opts)
}

fn extract_tar_bz2(opts: &ExtractOptions) -> Result<(), ArcError> {
    let f = BufReader::new(File::open(&opts.source)?);
    let mut tar = tar::Archive::new(BzDecoder::new(f));
    unpack_tar_with_progress(&mut tar, opts)
}

fn extract_tar_xz(opts: &ExtractOptions) -> Result<(), ArcError> {
    let f = BufReader::new(File::open(&opts.source)?);
    let mut tar = tar::Archive::new(XzDecoder::new(f));
    unpack_tar_with_progress(&mut tar, opts)
}

fn extract_tar_zst(opts: &ExtractOptions) -> Result<(), ArcError> {
    let f = BufReader::new(File::open(&opts.source)?);
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    unpack_tar_with_progress(&mut tar, opts)
}

fn extract_tar_lz4(opts: &ExtractOptions) -> Result<(), ArcError> {
    use lz4_flex::frame::FrameDecoder;
    let f = BufReader::new(File::open(&opts.source)?);
    let mut tar = tar::Archive::new(FrameDecoder::new(f));
    unpack_tar_with_progress(&mut tar, opts)
}

fn extract_tar_plain(opts: &ExtractOptions) -> Result<(), ArcError> {
    let f = BufReader::new(File::open(&opts.source)?);
    let mut tar = tar::Archive::new(f);
    unpack_tar_with_progress(&mut tar, opts)
}

// ── Zip ──────────────────────────────────────────────────────

fn extract_zip(opts: &ExtractOptions) -> Result<(), ArcError> {
    use zip::ZipArchive;

    let start = std::time::Instant::now();
    let f = File::open(&opts.source)?;
    let mut zip = ZipArchive::new(f)?;

    let total = zip.len() as u64;
    if let Some(cb) = &opts.on_progress {
        cb(ProgressEvent::Started { total_files: total });
    }

    let mut total_bytes = 0u64;
    let mut renamed = 0u64;
    let mut skipped = 0u64;

    for i in 0..zip.len() {
        let mut entry = match &opts.password {
            Some(pwd) => match zip.by_index_decrypt(i, pwd.as_bytes()) {
                Ok(Ok(file)) => file,
                Ok(Err(_)) => return Err(ArcError::Other("Invalid password".to_string())),
                Err(e) => return Err(e.into()),
            },
            None => zip.by_index(i)?,
        };

        let name = entry.name().to_string();
        
        // If specific targets are requested, skip others
        if let Some(targets) = &opts.targets {
            if !targets.contains(&name) {
                continue;
            }
        }

        total_bytes += entry.size();

        // Sanitise path — strip leading / and any ../ components
        let safe_name = entry
            .enclosed_name()
            .ok_or_else(|| ArcError::Other(format!("Unsafe path in zip entry #{i}")))?;
        let out_path = opts.dest.join(&safe_name);

        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
            if let Some(cb) = &opts.on_progress {
                cb(ProgressEvent::File {
                    name: name.clone(),
                    index: (i + 1) as u64,
                    total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(total),
                    bytes_done: total_bytes,
                    bytes_total: 0,
                });
            }
        } else {
            let final_path = if out_path.exists() {
                let action = if let Some(cb) = &opts.on_conflict {
                    cb(&name)
                } else {
                    ConflictAction::Replace
                };

                match action {
                    ConflictAction::Replace => Some(out_path.clone()),
                    ConflictAction::KeepBoth => {
                        let rp = unique_path(&out_path);
                        renamed += 1;
                        let display_name = rp.strip_prefix(&opts.dest)
                            .unwrap_or(&rp)
                            .to_string_lossy()
                            .to_string();
                        if let Some(cb) = &opts.on_progress {
                            cb(ProgressEvent::File {
                                name: format!("{} → {}", name, display_name),
                                index: (i + 1) as u64,
                                total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(total),
                                bytes_done: total_bytes,
                                bytes_total: 0,
                            });
                        }
                        Some(rp)
                    }
                    ConflictAction::Skip => {
                        skipped += 1;
                        if let Some(cb) = &opts.on_progress {
                            cb(ProgressEvent::File {
                                name: format!("[skipped] {}", name),
                                index: (i + 1) as u64,
                                total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(total),
                                bytes_done: total_bytes,
                                bytes_total: 0,
                            });
                        }
                        None
                    }
                }
            } else {
                if let Some(cb) = &opts.on_progress {
                    cb(ProgressEvent::File {
                        name: name.clone(),
                        index: (i + 1) as u64,
                        total: opts.targets.as_ref().map(|t| t.len() as u64).unwrap_or(total),
                        bytes_done: total_bytes,
                        bytes_total: 0,
                    });
                }
                Some(out_path.clone())
            };

            if let Some(fp) = final_path {
                if let Some(parent) = fp.parent() {
                    fs::create_dir_all(parent)?;
                }
                io::copy(&mut entry, &mut File::create(&fp)?)?;
            }
        }
    }

    if let Some(cb) = &opts.on_progress {
        if renamed > 0 || skipped > 0 {
            cb(ProgressEvent::Warning(format!("{} renamed, {} skipped due to conflicts", renamed, skipped)));
        }
        cb(ProgressEvent::Finished { total_bytes, elapsed_secs: start.elapsed().as_secs_f64() });
    }

    Ok(())
}

// ── Single-stream codecs ─────────────────────────────────────

/// Derive output filename: strip the codec extension from the source name.
fn stripped_name(opts: &ExtractOptions) -> PathBuf {
    let stem = opts
        .source
        .file_stem()
        .unwrap_or_else(|| opts.source.as_os_str());
    opts.dest.join(stem)
}

fn extract_single_gz(opts: &ExtractOptions) -> Result<(), ArcError> {
    let mut dec = GzDecoder::new(BufReader::new(File::open(&opts.source)?));
    io::copy(&mut dec, &mut File::create(stripped_name(opts))?)?;
    Ok(())
}

fn extract_single_bz2(opts: &ExtractOptions) -> Result<(), ArcError> {
    let mut dec = BzDecoder::new(BufReader::new(File::open(&opts.source)?));
    io::copy(&mut dec, &mut File::create(stripped_name(opts))?)?;
    Ok(())
}

fn extract_single_xz(opts: &ExtractOptions) -> Result<(), ArcError> {
    let mut dec = XzDecoder::new(BufReader::new(File::open(&opts.source)?));
    io::copy(&mut dec, &mut File::create(stripped_name(opts))?)?;
    Ok(())
}

fn extract_single_zst(opts: &ExtractOptions) -> Result<(), ArcError> {
    let mut dec = zstd::Decoder::new(BufReader::new(File::open(&opts.source)?))?;
    io::copy(&mut dec, &mut File::create(stripped_name(opts))?)?;
    Ok(())
}

fn extract_single_lz4(opts: &ExtractOptions) -> Result<(), ArcError> {
    use lz4_flex::frame::FrameDecoder;
    let mut dec = FrameDecoder::new(BufReader::new(File::open(&opts.source)?));
    io::copy(&mut dec, &mut File::create(stripped_name(opts))?)?;
    Ok(())
}

fn extract_rar(opts: &ExtractOptions) -> Result<(), ArcError> {
    use std::process::Command;

    let mut cmd = Command::new("unrar");
    cmd.arg("x").arg("-y");
    
    if let Some(pwd) = &opts.password {
        cmd.arg(format!("-p{}", pwd));
    } else {
        cmd.arg("-p-"); // do not prompt for password
    }
    
    cmd.arg(&opts.source);

    if let Some(targets) = &opts.targets {
        for t in targets {
            cmd.arg(t);
        }
    }

    cmd.arg(&opts.dest);

    let output = cmd.output().map_err(|e| ArcError::Other(format!("Failed to execute unrar: {}", e)))?;

    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        let out_msg = String::from_utf8_lossy(&output.stdout);
        return Err(ArcError::Other(format!("unrar failed: {}\n{}", err_msg, out_msg)));
    }

    Ok(())
}

// ── Single file extraction helpers ───────────────────────────

fn extract_file_zip(opts: &ExtractFileOptions) -> Result<(), ArcError> {
    use zip::ZipArchive;
    let f = File::open(&opts.source)?;
    let mut zip = ZipArchive::new(f)?;

    let mut entry = match &opts.password {
        Some(pwd) => match zip.by_name_decrypt(&opts.target_file, pwd.as_bytes()) {
            Ok(Ok(file)) => file,
            Ok(Err(_)) => return Err(ArcError::Other("Invalid password".into())),
            Err(e) => return Err(e.into()),
        },
        None => zip.by_name(&opts.target_file)?,
    };

    let out_path = opts.dest.join(opts.target_file.clone());
    if let Some(p) = out_path.parent() { fs::create_dir_all(p)?; }
    io::copy(&mut entry, &mut File::create(&out_path)?)?;
    Ok(())
}

fn extract_file_tar(opts: &ExtractFileOptions) -> Result<(), ArcError> {
    use std::io::Read;
    let f = File::open(&opts.source)?;
    
    // We must return a Boxed trait object to handle different compression types
    let reader: Box<dyn Read> = match opts.format {
        Format::TarGz  => Box::new(GzDecoder::new(f)),
        Format::TarBz2 => Box::new(BzDecoder::new(f)),
        Format::TarXz  => Box::new(XzDecoder::new(f)),
        Format::TarZst => Box::new(zstd::Decoder::new(f)?),
        Format::TarLz4 => {
            use lz4_flex::frame::FrameDecoder;
            Box::new(FrameDecoder::new(f))
        },
        _ => Box::new(f),
    };

    let mut archive = tar::Archive::new(reader);

    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.path()?.to_string_lossy() == opts.target_file {
            entry.unpack_in(&opts.dest)?;
            return Ok(());
        }
    }
    Err(ArcError::Other(format!("File {} not found in archive", opts.target_file)))
}

fn extract_file_rar(opts: &ExtractFileOptions) -> Result<(), ArcError> {
    use std::process::Command;
    let mut cmd = Command::new("unrar");
    cmd.arg("x").arg("-y");
    if let Some(pwd) = &opts.password {
        cmd.arg(format!("-p{}", pwd));
    } else {
        cmd.arg("-p-");
    }
    cmd.arg(&opts.source)
       .arg(&opts.target_file)
       .arg(&opts.dest);

    let output = cmd.output().map_err(|e| ArcError::Other(format!("unrar failed: {}", e)))?;
    if !output.status.success() {
        return Err(ArcError::Other(format!("unrar failed: {}", String::from_utf8_lossy(&output.stderr))));
    }
    Ok(())
}



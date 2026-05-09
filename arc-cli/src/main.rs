use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};

use arc_core::{
    compress, detect_format, extract, list_archive,
    CompressOptions, ExtractOptions, Format,
    detect::by_extension,
};

// ── CLI schema (clap derive) ─────────────────────────────────

#[derive(Parser)]
#[command(
    name    = "arc",
    about   = "Arc — a fast, native Linux archive manager",
    version,
    author
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new archive  [alias: c]
    #[command(alias = "c")]
    Compress {
        /// Output path — extension decides the format (.tar.gz, .zip, .zst …)
        #[arg(short, long)]
        output: PathBuf,

        /// Files or directories to include
        #[arg(required = true)]
        sources: Vec<PathBuf>,

        /// Compression level 1–9  (default: 6)
        #[arg(short, long, default_value_t = 6)]
        level: u32,

        /// Password for encrypted output (zip AES)
        #[arg(short, long)]
        password: Option<String>,
    },

    /// Extract an archive  [alias: x]
    #[command(alias = "x")]
    Extract {
        /// Archive to extract
        archive: PathBuf,

        /// Destination directory  (default: current directory)
        #[arg(short, long, default_value = ".")]
        dest: PathBuf,

        /// Password for encrypted archives
        #[arg(short, long)]
        password: Option<String>,
    },

    /// List contents of an archive  [alias: l]
    #[command(alias = "l")]
    List {
        /// Archive to inspect
        archive: PathBuf,

        /// Human-readable sizes
        #[arg(short = 'H', long)]
        human: bool,
    },

    /// Test archive integrity  [alias: t]
    #[command(alias = "t")]
    Test {
        /// Archive to test
        archive: PathBuf,
    },

    /// Show summary information about an archive
    Info {
        /// Archive to inspect
        archive: PathBuf,
    },
}

// ── main ─────────────────────────────────────────────────────

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Cmd::Compress { output, sources, level, password } => {
            let format = by_extension(&output).ok_or_else(|| anyhow::anyhow!(
                "Cannot determine format from '{}'. \
                 Use a recognised extension: .tar.gz .tar.xz .tar.zst .zip .gz …",
                output.display()
            ))?;

            println!(
                "  Compressing {} source(s) → \x1b[1m{}\x1b[0m  [{}]",
                sources.len(), output.display(), format
            );

            let pb = spinner("Compressing…");
            compress(CompressOptions { format, level, output: output.clone(), sources, on_progress: None, password })
                .with_context(|| format!("Compression failed"))?;
            pb.finish_with_message(format!("✓  Written to {}", output.display()));
        }

        Cmd::Extract { archive, dest, password } => {
            let format = detect_format(&archive)
                .with_context(|| format!("Cannot detect format of '{}'", archive.display()))?;

            println!(
                "  Extracting \x1b[1m{}\x1b[0m  [{}]  →  {}",
                archive.display(), format, dest.display()
            );

            let pb = spinner("Extracting…");
            extract(ExtractOptions { format, source: archive.clone(), dest: dest.clone(), on_progress: None, password, targets: None, on_conflict: Some(Box::new(|_| arc_core::ConflictAction::Replace)) })
                .with_context(|| "Extraction failed")?;
            pb.finish_with_message(format!("✓  Extracted to {}", dest.display()));
        }

        Cmd::List { archive, human } => {
            let format = detect_format(&archive)
                .with_context(|| format!("Cannot detect format of '{}'", archive.display()))?;

            let entries = list_archive(&archive, &format)
                .with_context(|| "Failed to read archive contents")?;

            println!("\n  \x1b[1m{}\x1b[0m  [{}]\n", archive.display(), format);
            println!("  {:>12}  {:>12}  {}", "Size", "Compressed", "Name");
            println!("  {}", "─".repeat(64));

            for e in &entries {
                let size = fmt_size(e.size, human);
                let comp = e.compressed_size
                    .map(|s| fmt_size(s, human))
                    .unwrap_or_else(|| "—".into());
                let icon = if e.is_dir { "📁 " } else { "   " };
                println!("  {:>12}  {:>12}  {}{}", size, comp, icon, e.name);
            }

            println!("  {}", "─".repeat(64));
            let total: u64 = entries.iter().map(|e| e.size).sum();
            println!("  {} entries  ·  {} total\n", entries.len(), fmt_size(total, true));
        }

        Cmd::Test { archive } => {
            let format = detect_format(&archive)
                .with_context(|| format!("Cannot detect format of '{}'", archive.display()))?;

            print!("  Testing {}  [{}] … ", archive.display(), format);
            match list_archive(&archive, &format) {
                Ok(entries) => println!("\x1b[32mOK\x1b[0m  ({} entries)", entries.len()),
                Err(e)      => println!("\x1b[31mFAIL\x1b[0m  {e}"),
            }
        }

        Cmd::Info { archive } => {
            let format = detect_format(&archive)
                .with_context(|| format!("Cannot detect format of '{}'", archive.display()))?;

            let meta = std::fs::metadata(&archive)?;
            println!("\n  \x1b[1mArchive\x1b[0m  {}", archive.display());
            println!("  Format   {}", format);
            println!("  Size     {}", fmt_size(meta.len(), true));

            if let Ok(entries) = list_archive(&archive, &format) {
                let total_uncompressed: u64 = entries.iter().map(|e| e.size).sum();
                println!("  Entries  {}", entries.len());
                println!("  Content  {} uncompressed", fmt_size(total_uncompressed, true));
                if total_uncompressed > 0 {
                    let ratio = meta.len() as f64 / total_uncompressed as f64 * 100.0;
                    println!("  Ratio    {:.1}%", ratio);
                }
            }
            println!();
        }
    }

    Ok(())
}

// ── Helpers ──────────────────────────────────────────────────

fn spinner(msg: &'static str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .template("  {spinner:.cyan} {msg}")
            .unwrap(),
    );
    pb.set_message(msg);
    pb.enable_steady_tick(std::time::Duration::from_millis(80));
    pb
}

fn fmt_size(bytes: u64, human: bool) -> String {
    if !human { return bytes.to_string(); }
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    if bytes >= GB      { format!("{:.2} GB", bytes as f64 / GB as f64) }
    else if bytes >= MB { format!("{:.1} MB", bytes as f64 / MB as f64) }
    else if bytes >= KB { format!("{:.1} KB", bytes as f64 / KB as f64) }
    else                { format!("{bytes} B") }
}

/// A callable that receives progress events during long operations.
/// Box it and store inside CompressOptions / ExtractOptions.
pub type ProgressCallback = Box<dyn Fn(ProgressEvent) + Send + Sync>;

/// What to do when an extracted file already exists at the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    /// Overwrite the existing file.
    Replace,
    /// Keep both — auto-rename the new file (e.g. `file(1).txt`).
    KeepBoth,
    /// Skip — do not extract this file.
    Skip,
}

/// Called from the extraction thread when a file conflict is detected.
/// Receives the relative path of the conflicting file.
/// Must return synchronously (the extraction thread blocks until the user decides).
pub type ConflictCallback = Box<dyn Fn(&str) -> ConflictAction + Send + Sync>;

#[derive(Debug, Clone)]
pub enum ProgressEvent {
    /// Emitted once before processing begins.
    Started { total_files: u64 },
    /// Emitted for each file as it is processed.
    File {
        name:        String,
        index:       u64,
        total:       u64,
        bytes_done:  u64,
        bytes_total: u64,
    },
    /// Emitted on successful completion.
    Finished { total_bytes: u64, elapsed_secs: f64 },
    /// Non-fatal warning during processing.
    Warning(String),
}

//! arc-core — format detection, compression, extraction, and listing.
//!
//! Everything the CLI and GUI build on top of.

pub mod compress;
pub mod detect;
pub mod error;
pub mod extract;
pub mod formats;
pub mod list;
pub mod progress;

// Flatten the most-used names to crate root
pub use compress::{compress, CompressOptions};
pub use detect::detect_format;
pub use error::ArcError;
pub use extract::{extract, ExtractOptions, extract_file, ExtractFileOptions};
pub use formats::Format;
pub use list::{list_archive, ArchiveEntry};
pub use progress::{ProgressCallback, ProgressEvent, ConflictAction, ConflictCallback};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ArcError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Unsupported or unknown format: {0}")]
    UnsupportedFormat(String),

    #[error("Could not detect archive format — try adding a recognised extension")]
    DetectionFailed,

    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Operation cancelled by caller")]
    Cancelled,

    #[error("LZ4 error: {0}")]
    Lz4(String),

    #[error("{0}")]
    Other(String),
}

impl From<lz4_flex::frame::Error> for ArcError {
    fn from(e: lz4_flex::frame::Error) -> Self {
        ArcError::Lz4(e.to_string())
    }
}

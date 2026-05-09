use std::fmt;

/// Every archive / compression format Arc understands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    // Compressed tarballs
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    TarLz4,
    // Plain tar
    Tar,
    // Container formats
    Zip,
    SevenZip,
    Rar,
    // Single-stream codecs
    Gz,
    Bz2,
    Xz,
    Zst,
    Lz4,
}

impl Format {
    /// Canonical file extension (without leading dot).
    pub fn extension(&self) -> &'static str {
        match self {
            Self::TarGz    => "tar.gz",
            Self::TarBz2   => "tar.bz2",
            Self::TarXz    => "tar.xz",
            Self::TarZst   => "tar.zst",
            Self::TarLz4   => "tar.lz4",
            Self::Tar      => "tar",
            Self::Zip      => "zip",
            Self::SevenZip => "7z",
            Self::Rar      => "rar",
            Self::Gz       => "gz",
            Self::Bz2      => "bz2",
            Self::Xz       => "xz",
            Self::Zst      => "zst",
            Self::Lz4      => "lz4",
        }
    }

    /// True when Arc can write this format (reading is broader).
    pub fn can_write(&self) -> bool {
        !matches!(self, Self::Rar | Self::SevenZip)
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.extension())
    }
}

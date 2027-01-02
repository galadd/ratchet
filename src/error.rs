use std::fmt;

#[derive(Debug)]
pub enum StorageError {
    Io(std::io::Error),
    InvalidSegmentHeader,
    UnsupportedFormatVersion(u16),
    SegmentIdMismatch,
    SegmentFull,
    RecordTooLarge,
    InvalidRecordId,
    CorruptRecord,
    ChecksumMismatch,
    IntegerOverflow,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::InvalidSegmentHeader => write!(f, "invalid segment header"),
            Self::UnsupportedFormatVersion(v) => write!(f, "unsupported format version: {v}"),
            Self::SegmentIdMismatch => write!(f, "segment ID mismatch"),
            Self::SegmentFull => write!(f, "segment is full"),
            Self::RecordTooLarge => write!(f, "record exceeds usable segment capacity"),
            Self::InvalidRecordId => write!(f, "invalid record ID"),
            Self::CorruptRecord => write!(f, "corrupt record"),
            Self::ChecksumMismatch => write!(f, "record checksum mismatch"),
            Self::IntegerOverflow => write!(f, "integer overflow in size calculation"),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for StorageError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

pub type Result<T> = std::result::Result<T, StorageError>;

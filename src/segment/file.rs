use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{Result, StorageError};
use crate::format::{
    FLAG_SEALED, FORMAT_VERSION, FRAME_OVERHEAD, HEADER_CRC_OFFSET, HEADER_SIZE, SEGMENT_MAGIC,
    crc32,
};

/// Explicitly encoded 64-byte segment header (never a Rust struct dump).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentHeader {
    pub version: u16,
    pub header_len: u16,
    pub flags: u32,
    pub segment_id: u32,
    pub max_size: u64,
}

impl SegmentHeader {
    pub fn new(segment_id: u32, max_size: u64) -> Result<Self> {
        if max_size < (HEADER_SIZE + FRAME_OVERHEAD) as u64 {
            return Err(StorageError::InvalidSegmentHeader);
        }
        Ok(Self {
            version: FORMAT_VERSION,
            header_len: HEADER_SIZE as u16,
            flags: 0,
            segment_id,
            max_size,
        })
    }

    pub fn encode(&self) -> [u8; HEADER_SIZE] {
        let mut buf = [0u8; HEADER_SIZE];
        buf[0..8].copy_from_slice(&SEGMENT_MAGIC);
        buf[8..10].copy_from_slice(&self.version.to_le_bytes());
        buf[10..12].copy_from_slice(&self.header_len.to_le_bytes());
        buf[12..16].copy_from_slice(&self.flags.to_le_bytes());
        buf[16..20].copy_from_slice(&self.segment_id.to_le_bytes());
        buf[20..28].copy_from_slice(&self.max_size.to_le_bytes());
        // 28..60 reserved, zero-filled.
        let checksum = crc32(&buf[..HEADER_CRC_OFFSET]).to_le_bytes();
        buf[HEADER_CRC_OFFSET..HEADER_SIZE].copy_from_slice(&checksum);
        buf
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < HEADER_SIZE || data[0..8] != SEGMENT_MAGIC {
            return Err(StorageError::InvalidSegmentHeader);
        }
        let version = u16::from_le_bytes(data[8..10].try_into().unwrap());
        if version != FORMAT_VERSION {
            return Err(StorageError::UnsupportedFormatVersion(version));
        }
        let header_len = u16::from_le_bytes(data[10..12].try_into().unwrap());
        if header_len as usize != HEADER_SIZE {
            return Err(StorageError::InvalidSegmentHeader);
        }
        let stored_crc =
            u32::from_le_bytes(data[HEADER_CRC_OFFSET..HEADER_SIZE].try_into().unwrap());
        if crc32(&data[..HEADER_CRC_OFFSET]) != stored_crc {
            return Err(StorageError::InvalidSegmentHeader);
        }
        let flags = u32::from_le_bytes(data[12..16].try_into().unwrap());
        if flags & !FLAG_SEALED != 0 {
            return Err(StorageError::InvalidSegmentHeader);
        }
        let segment_id = u32::from_le_bytes(data[16..20].try_into().unwrap());
        let max_size = u64::from_le_bytes(data[20..28].try_into().unwrap());
        if max_size < (HEADER_SIZE + FRAME_OVERHEAD) as u64 {
            return Err(StorageError::InvalidSegmentHeader);
        }
        Ok(Self {
            version,
            header_len,
            flags,
            segment_id,
            max_size,
        })
    }
}

/// An open segment file with a validated header.
#[derive(Debug)]
pub struct SegmentFile {
    file: File,
    header: SegmentHeader,
    path: PathBuf,
}

impl SegmentFile {
    pub fn create(path: impl AsRef<Path>, segment_id: u32, max_size: u64) -> Result<Self> {
        let header = SegmentHeader::new(segment_id, max_size)?;
        let path = path.as_ref().to_path_buf();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        // The header is synchronized before returning, so an existing file
        // always has a durable, valid header.
        if let Err(err) = file
            .write_all(&header.encode())
            .and_then(|_| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(err.into());
        }
        Ok(Self { file, header, path })
    }

    pub fn open(path: impl AsRef<Path>, expected_segment_id: u32) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path)?;
        let mut buf = [0u8; HEADER_SIZE];
        file.read_exact(&mut buf)?;
        let header = SegmentHeader::decode(&buf)?;
        if header.segment_id != expected_segment_id {
            return Err(StorageError::SegmentIdMismatch);
        }
        Ok(Self { file, header, path })
    }

    pub fn header(&self) -> &SegmentHeader {
        &self.header
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn segment_id(&self) -> u32 {
        self.header.segment_id
    }

    pub fn max_size(&self) -> u64 {
        self.header.max_size
    }

    /// Current length of the underlying file in bytes.
    pub fn file_len(&self) -> Result<u64> {
        Ok(self.file.metadata()?.len())
    }
}
